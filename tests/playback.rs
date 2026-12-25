use std::collections::BTreeSet;

use proptest::prelude::*;
use vibes::playback::{Entry, Player, Repeat, Status, Update, UpdateEffect};

fn ids(entries: &[Entry]) -> Vec<u64> {
    entries.iter().map(|e| e.id).collect()
}

proptest! {
    #[test]
    fn canonical_order_tracks_committed_edits(ops in prop::collection::vec((0..10u8,any::<u8>()),1..160)) {
        let mut p=Player::default();
        let mut canonical=ids(p.queue());
        let mut undo=None;
        for (op,n) in ops {
            let at=usize::from(n) % p.queue().len().max(1);
            let current=p.playing();
            let order=ids(p.queue());
            let prior=(canonical.clone(),order.clone(),p.shuffled());
            let revision=p.revision();
            match op {
                0|1 => {
                    let before=p.queue().len();
                    prop_assert!(p.insert(&[4],op==1));
                    let index=if op==1 {(p.current()+1).min(before)} else {before};
                    let entry=p.queue()[index];
                    let dest=if op==1 {canonical.iter().position(|&id|id==current.id).map_or(0,|i|i+1)} else {canonical.len()};
                    canonical.insert(dest,entry.id);
                }
                2 if !order.is_empty() => {
                    canonical.retain(|&id|id!=order[at]);
                    p.remove(at);
                    if order[at]==current.id {prop_assert!(p.paused);}
                }
                3|4 => {
                    let dest=p.move_entry(at, if op==3 {-1} else {1});
                    if !p.shuffled() && at!=dest {
                        let e=canonical.remove(at);
                        canonical.insert(dest,e);
                    }
                }
                5 => {
                    p.shuffle().unwrap();
                    if p.shuffled() {
                        let end=(p.current()+1).min(order.len());
                        prop_assert_eq!(&order[..end],&ids(p.queue())[..end]);
                    }
                }
                6=>p.play(at),
                7=>p.skip(1),
                8=>{
                    if p.undo() {
                        let (old,active,shuffled)=undo.take().unwrap();
                        canonical=old;
                        prop_assert_eq!(ids(p.queue()),active);
                        prop_assert_eq!(p.shuffled(),shuffled);
                    }
                }
                _=>p.cycle_repeat(),
            }
            if op!=8 && revision!=p.revision() {undo=Some(prior);}
            if !matches!(op,6|7) && canonical.contains(&current.id) { prop_assert_eq!(p.playing(),current); }
            prop_assert!(p.current()<p.queue().len().max(1));
            let set:BTreeSet<_>=ids(p.queue()).into_iter().collect();
            prop_assert_eq!(set.len(),p.queue().len());
            prop_assert_eq!(set,canonical.iter().copied().collect());
            if !p.shuffled() {prop_assert_eq!(ids(p.queue()),canonical.clone());}
        }
    }
}

#[test]
fn explicit_skip_overrides_repeat_one_and_empty_is_safe() {
    let mut p = Player::default();
    p.cycle_repeat();
    p.skip(-1);
    assert_eq!(p.current(), 2);
    p.skip(1);
    p.cycle_repeat();
    assert_eq!(p.repeat, Repeat::One);
    let entry = p.playing();
    p.advance(p.duration() - p.seconds);
    assert_eq!(p.playing(), entry);
    assert_eq!(p.seconds, 0);
    p.skip(1);
    assert_ne!(p.playing(), entry);
    while !p.queue().is_empty() {
        p.remove(0);
    }
    p.toggle();
    p.advance(1);
    assert!(p.paused && p.queue().is_empty());
    assert!(p.undo() && p.paused);
    assert!(p.append(&[4]));
    p.play(1);
    assert!(!p.undo());
    assert!(!p.append(&[4; 10000]));
}

#[test]
fn stale_progress_and_late_eof_are_rejected_after_seek_or_replacement() {
    let mut p = Player::local(&[1001, 1001], true);
    let mut u = Update {
        levels: None,
        generation: p.intent().generation,
        seek: 0,
        status: Status::Playing,
        seconds: 10,
        duration: 60,
    };
    p.apply(u);
    p.seek_to(20);
    p.apply(u);
    assert_eq!(p.seconds, 20);
    u.seek = p.intent().seek;
    u.status = Status::Ended;
    p.skip(1);
    let entry = p.playing();
    p.apply(u);
    assert_eq!(p.playing(), entry);
    assert_eq!(p.status, Status::Loading);
    p.advance(90);
    assert_eq!(p.seconds, 0);
    u.generation = p.intent().generation;
    p.apply(u);
    assert_eq!(p.status, Status::Ended);
    assert!(p.paused);
}

#[test]
fn old_end_restarts_one_occurrence_preserving_the_latest_intent() {
    for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
        for paused in [true, false] {
            let mut p = Player::local(&[1001, 1001], true);
            p.repeat = repeat;
            let sample = Update {
                levels: None,
                generation: p.intent().generation,
                seek: 0,
                status: Status::Playing,
                seconds: 10,
                duration: 120,
            };
            p.apply(sample);
            let end = Update {
                status: Status::Ended,
                ..sample
            };
            p.seek_to(60);
            p.seek_to(75);
            p.set_volume(90);
            p.muted = true;
            if paused {
                p.toggle();
            }
            let desired = p.intent();
            let revision = p.revision();
            assert_eq!(p.apply(end), UpdateEffect::RestartSeek);
            assert_eq!(
                p.intent(),
                vibes::playback::Intent {
                    generation: desired.generation + 1,
                    ..desired
                }
            );
            assert_eq!(p.duration(), 120);
            assert_eq!(p.revision(), revision);
            assert_eq!(p.apply(end), UpdateEffect::Ignored);
            assert_eq!(
                p.apply(Update {
                    generation: p.intent().generation,
                    seek: desired.seek,
                    ..end
                }),
                UpdateEffect::Ended
            );
            assert_eq!(p.current(), usize::from(repeat != Repeat::One));
            assert_eq!(p.paused, paused);
        }
    }
}

#[test]
fn stop_wins_over_pending_end_and_an_accepted_end_only_advances_once() {
    let mut p = Player::local(&[1001, 1002], true);
    let end = Update {
        levels: None,
        generation: p.intent().generation,
        seek: 0,
        status: Status::Ended,
        seconds: 90,
        duration: 90,
    };
    assert_eq!(p.apply(end), UpdateEffect::Ended);
    assert_eq!(p.current(), 1);
    assert_eq!(p.apply(end), UpdateEffect::Ignored);
    let sample = Update {
        generation: p.intent().generation,
        status: Status::Playing,
        ..end
    };
    p.apply(sample);
    p.seek_to(75);
    p.stop();
    let stopped = p.intent();
    assert_eq!(
        p.apply(Update {
            status: Status::Ended,
            ..sample
        }),
        UpdateEffect::Ignored
    );
    assert_eq!(p.intent(), stopped);
}

#[test]
fn failure_pauses_but_only_matching_samples_can_move_the_retry_position() {
    for paused in [true, false] {
        for current in [true, false] {
            let mut player = Player::local(&[1001], true);
            let start = player.intent();
            let sample = Update {
                levels: None,
                generation: start.generation,
                seek: start.seek,
                status: Status::Playing,
                seconds: 10,
                duration: 120,
            };
            player.apply(sample);
            player.seek_to(75);
            if paused {
                player.toggle();
            }
            let failure = Update {
                levels: None,
                seek: if current {
                    player.intent().seek
                } else {
                    start.seek
                },
                duration: 100,
                status: Status::Failed("offline"),
                ..sample
            };
            player.apply(failure);
            assert!(player.paused && player.status.failed());
            let expected = if current { (10, 100) } else { (75, 120) };
            assert_eq!((player.seconds, player.duration()), expected);
            player.toggle();
            let retry = player.intent();
            assert_eq!(retry.generation, start.generation + 1);
            assert_eq!(retry.seconds, expected.0);
            assert!(!retry.paused);
            player.apply(failure);
            assert_eq!(player.intent(), retry);
            player.stop();
            let stopped = player.intent();
            player.apply(Update {
                generation: stopped.generation,
                ..failure
            });
            assert_eq!(player.intent(), stopped);
            assert_eq!(player.status, Status::Ended);
        }
    }
}

#[test]
fn volume_steps_span_minus_sixty_db_to_unity_with_a_separate_zero() {
    let mut p = Player::default();
    p.set_volume(0);
    assert_eq!(p.intent().volume.gain(), 0.0);
    assert!(p.intent().muted);
    assert!(!p.muted);

    for step in 1..=30 {
        p.adjust_volume(1);
        let intent = p.intent();
        assert!(!intent.muted);
        assert_eq!(intent.volume.step(), step);
        let db = 20.0 * intent.volume.gain().log10();
        let expected = -60.0 + f64::from(step - 1) * 60.0 / 29.0;
        assert!((db - expected).abs() < 1e-10);
        p.set_volume(p.volume());
        assert_eq!(p.intent().volume, intent.volume);
    }
    assert_eq!(p.intent().volume.gain(), 1.0);
    p.muted = true;
    p.adjust_volume(-30);
    p.adjust_volume(1);
    assert!(p.intent().muted);
    assert_eq!(p.volume_step(), 1);
}

#[test]
fn exact_percentages_preserve_gain_order_and_wheel_direction() {
    let mut p = Player::default();
    let mut last_gain = 0.0;
    for percent in 0..=100 {
        p.set_volume(percent);
        let intent = p.intent();
        assert_eq!(p.volume(), percent);
        assert_eq!(intent.muted, percent == 0);
        assert_eq!(intent.volume.step() == 0, percent == 0);
        let gain = intent.volume.gain();
        if percent > 0 {
            assert!(gain > last_gain && gain <= 1.0, "{percent}%");
        }
        last_gain = gain;
        p.adjust_volume(1);
        assert_eq!(p.volume() > percent, percent < 100);
        p.set_volume_fraction(f64::from(percent) / 100.0);
        assert_eq!(p.intent().volume, intent.volume);
        p.adjust_volume(-1);
        assert_eq!(p.volume() < percent, percent > 0);
    }
    p.set_volume(5);
    p.adjust_volume(1);
    assert_eq!(p.volume(), 7);
    p.set_volume(5);
    p.adjust_volume(-1);
    assert_eq!(p.volume(), 3);
}

#[test]
fn volume_clamps_before_crossing_the_decoder_boundary() {
    let mut p = Player::default();
    p.set_volume(u8::MAX);
    assert_eq!(p.intent().volume.percent(), 100);
    p.adjust_volume(i8::MIN);
    assert_eq!(p.intent().volume.percent(), 0);
    p.adjust_volume(i8::MAX);
    assert_eq!(p.volume(), 100);
}

#[test]
fn seek_during_stream_recovery_survives_a_late_update_without_duration() {
    let mut player = Player::local(&[1001, 1002], true);
    let start = player.intent();
    let recovery = Update {
        levels: None,
        generation: start.generation,
        seek: start.seek,
        status: Status::Recovering,
        seconds: 12,
        duration: 0,
    };
    player.apply(recovery);
    player.toggle();
    player.seek_stream(7);
    let target = player.intent();
    assert_eq!(target.seconds, 7);
    assert_ne!(target.seek, start.seek);
    assert_eq!(player.apply(recovery), UpdateEffect::Ignored);
    assert_eq!(player.intent(), target);
    player.apply(Update {
        status: Status::Failed("Audio link denied (403)"),
        ..recovery
    });
    player.toggle();
    assert_eq!(player.intent().seconds, 7);
    assert_eq!(player.intent().entry, start.entry);
}

#[test]
fn unknown_duration_cannot_spin_on_repeat_or_seek() {
    let mut demo = Player::default();
    assert!(demo.append(&[25]));
    demo.play(demo.queue().len() - 1);
    demo.repeat = Repeat::One;
    demo.advance(1);
    assert!(demo.paused && demo.status.failed());

    let mut player = Player::local(&[1001], true);
    let before = player.intent();
    player.seek_to(u32::MAX);
    assert_eq!(player.intent(), before);
    assert!(Player::local(&[], true).intent().stopped);
    assert!(Player::local(&vec![1; 10_001], true).status.failed());
}
