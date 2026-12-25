use super::*;
use crate::youtube::{api::Row, library::Library};
use info::Info;
use vibes::{
    app::App,
    lyrics::Sheet,
    playback::{Repeat, Status as AudioStatus},
};

async fn playing() -> (App, Library, Fake, Vec<Row>) {
    let mut account = songs(0);
    let mut library = Library::default();
    let config =
        Config::parse("schema_version=1\n[keys]\ncomments='F3'\nlyrics='L'\nrelated='F4'").unwrap();
    let mut app = App::music(config, true);
    app.resize(120, 35);
    app.show_music(
        library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap(),
    );
    let entries = account.read(library.entries(0, 0).unwrap()).await.unwrap();
    let rows = entries.rows.clone();
    app.show_music(library.store(entries, Some(0)).unwrap());
    app.play_music(1);
    app.player.status = AudioStatus::Playing;
    app.player.seconds = 5;
    app.input(Char('z').into(), 0);
    assert_eq!(app.lyrics_target(), None);
    (app, library, account, rows)
}

#[tokio::test]
async fn preload_requires_active_playback_and_follows_queue_order() {
    let (mut app, _, _, _) = playing().await;
    let p = &mut app.player;
    assert_eq!(Info::for_player(p, false), Info::default());
    assert_eq!(
        Info::for_player(p, true),
        Info {
            lyrics: Some(1),
            keep_lyrics: None,
            comments: Some(1),
            related: Some(1),
            next: Some(3),
        }
    );
    p.toggle();
    assert_eq!(Info::for_player(p, true), Info::default());
    p.toggle();
    p.seconds = 1;
    assert_eq!(
        Info::for_player(p, true),
        Info {
            lyrics: Some(1),
            ..Info::default()
        }
    );
    p.play(1);
    assert_eq!(
        Info::for_player(p, true),
        Info {
            keep_lyrics: Some(3),
            ..Info::default()
        }
    );
    p.seconds = 5;
    p.status = AudioStatus::Playing;
    p.repeat = Repeat::Off;
    assert_eq!(Info::for_player(p, true).next, None);
    p.repeat = Repeat::All;
    assert_eq!(Info::for_player(p, true).next, Some(1));
    p.repeat = Repeat::One;
    assert_eq!(Info::for_player(p, true).next, None);
    p.stop();
    assert_eq!(Info::for_player(p, true), Info::default());
}

#[tokio::test]
async fn pending_next_lyrics_survive_the_transition_only_while_allowed() {
    for allowed in [true, false] {
        let (mut app, library, _, _) = playing().await;
        let plan = Info::for_player(&app.player, true);
        let mut lyrics = lyrics::Lyrics::default();
        lyrics.sync(&mut app, &library, true, &plan);
        lyrics.complete(&mut app, &library, Ok(None));
        lyrics.sync(&mut app, &library, true, &plan);
        app.player.play(1);
        for status in [
            AudioStatus::Loading,
            AudioStatus::Buffering(10),
            AudioStatus::Playing,
        ] {
            app.player.status = status;
            let plan = Info::for_player(&app.player, allowed);
            lyrics.sync(&mut app, &library, true, &plan);
        }
        lyrics.complete(
            &mut app,
            &library,
            Ok(Some(Sheet {
                lines: vec![(Some(3), "next".into())],
                alternate: None,
            })),
        );
        assert!(app.sheet().is_none());
        app.input(Char('L').into(), 1);
        lyrics.sync(&mut app, &library, true, &Info::default());
        assert_eq!(app.sheet().is_some(), allowed);
    }
}

#[tokio::test]
async fn next_lyrics_follow_the_recording_into_a_different_playlist() {
    let (mut app, mut library, _, rows) = playing().await;
    let mut lyrics = lyrics::Lyrics::default();
    let plan = Info::for_player(&app.player, true);
    lyrics.sync(&mut app, &library, true, &plan);
    lyrics.complete(&mut app, &library, Ok(None));
    lyrics.sync(&mut app, &library, true, &plan);

    // Both rows have the same title. Only the second is the pending recording.
    app.show_music(
        library
            .radio(vec![rows[0].clone(), rows[2].clone()])
            .unwrap(),
    );
    app.play_music(5);
    let loading = Info::for_player(&app.player, true);
    assert_eq!(loading.keep_lyrics, Some(5));
    lyrics.sync(&mut app, &library, true, &loading);
    lyrics.complete(
        &mut app,
        &library,
        Ok(Some(Sheet {
            lines: vec![(Some(3), "pending".into())],
            alternate: None,
        })),
    );
    assert!(app.sheet().is_none());
    app.input(Char('L').into(), 1);
    lyrics.sync(&mut app, &library, true, &Info::default());
    assert_eq!(app.lyrics_target(), Some(5));
    assert_eq!(app.sheet().unwrap().lines[0].1, "pending");
}

#[tokio::test]
async fn hidden_results_wait_for_their_tab_and_song() {
    let (mut app, mut library, _, rows) = playing().await;
    let plan = Info::for_player(&app.player, true);
    let mut lyrics = lyrics::Lyrics::default();
    let mut related = related::Related::default();
    for title in ["first", "next"] {
        lyrics.sync(&mut app, &library, true, &plan);
        lyrics.complete(
            &mut app,
            &library,
            Ok(Some(Sheet {
                lines: vec![(Some(3), title.into())],
                alternate: None,
            })),
        );
        assert!(app.sheet().is_none());
        assert_eq!(app.lyrics_target(), None);
    }
    related.sync(&mut app, &mut library, true, plan.related);
    related.complete(&mut app, &mut library, Ok(rows));
    assert_eq!(app.related_target(), None);
    assert!(library.track(4).is_none());
    app.input(Char('L').into(), 1);
    lyrics.sync(&mut app, &library, true, &plan);
    assert_eq!(app.sheet().unwrap().lines[0].1, "first");
    app.input(F(4).into(), 2);
    related.sync(&mut app, &mut library, true, plan.related);
    app.input(Enter.into(), 3);
    assert_eq!(app.queue_cursor, 1);
    assert_eq!(app.player.queue().len(), 2);
    app.player.play(1);
    app.input(Char('L').into(), 4);
    lyrics.sync(&mut app, &library, true, &Info::default());
    assert_eq!(app.sheet().unwrap().lines[0].1, "next");
}

#[tokio::test(start_paused = true)]
async fn comments_preload_is_scoped_cancellable_and_reused_until_expiry() {
    let (mut app, library, account, _) = playing().await;
    let mut thread = comments::Thread::default();
    let plan = Info::for_player(&app.player, true);
    thread.sync(&mut app, &library, &account, plan.comments);
    let wait = Duration::from_secs(1);
    assert!(tokio::time::timeout(wait, thread.next()).await.is_err());
    app.enable_public_comments();
    thread.sync(&mut app, &library, &account, plan.comments);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), thread.next())
            .await
            .is_err()
    );
    thread.sync(&mut app, &library, &account, None);
    assert!(tokio::time::timeout(wait, thread.next()).await.is_err());
    assert_eq!(account.comment_reads.get(), 0);
    thread.sync(&mut app, &library, &account, plan.comments);
    let result = thread.next().await;
    thread.complete(&mut app, result).unwrap();
    assert!(app.notes().next().is_none());
    app.input(F(3).into(), 1);
    thread.sync(&mut app, &library, &account, plan.comments);
    assert_eq!(app.notes().next(), Some("Hello!"));
    app.input(Enter.into(), 2);
    thread.sync(&mut app, &library, &account, plan.comments);
    let replies = thread.next().await;
    thread.complete(&mut app, replies).unwrap();
    assert_eq!(account.comment_reads.get(), 2);
    tokio::time::advance(Duration::from_secs(301)).await;
    thread.sync(&mut app, &library, &account, plan.comments);
    assert!(tokio::time::timeout(wait, thread.next()).await.is_err());
    assert_eq!(app.thread_target(), Some((1, 0)));
    app.input(Char('z').into(), 3);
    thread.sync(&mut app, &library, &account, plan.comments);
    let result = thread.next().await;
    thread.complete(&mut app, result).unwrap();
    assert_eq!(account.comment_reads.get(), 3);
    assert!(account.posted.is_empty());
}

#[tokio::test(start_paused = true)]
async fn opening_comments_uses_the_pending_read_and_quota_errors_back_off() {
    let (mut app, library, account, _) = playing().await;
    app.enable_public_comments();
    let mut thread = comments::Thread::default();
    thread.sync(&mut app, &library, &account, Some(1));
    let short = Duration::from_millis(200);
    assert!(tokio::time::timeout(short, thread.next()).await.is_err());
    app.input(F(3).into(), 1);
    thread.sync(&mut app, &library, &account, Some(1));
    let posts = tokio::time::timeout(short, thread.next()).await.unwrap();
    thread.complete(&mut app, posts).unwrap();
    assert_eq!(account.comment_reads.get(), 1);
    assert_eq!(app.notes().next(), Some("Hello!"));
    app.input(Char('z').into(), 2);
    thread.sync(&mut app, &library, &account, Some(1));
    app.input(F(3).into(), 3);
    thread.sync(&mut app, &library, &account, Some(1));
    assert_eq!(app.notes().next(), Some("Hello!"));
    thread.invalidate(library.track(1).unwrap().track.as_ref().unwrap());
    thread.sync(&mut app, &library, &account, Some(1));
    assert!(app.notes().next().is_none());
    thread.complete(&mut app, Err(Error::Busy)).unwrap();
    app.input(Char('z').into(), 4);
    thread.sync(&mut app, &library, &account, Some(1));
    assert!(
        tokio::time::timeout(Duration::from_secs(3), thread.next())
            .await
            .is_err()
    );
    assert_eq!(account.comment_reads.get(), 1);
}

#[test]
fn recent_recordings_are_bounded_and_deduplicated() {
    let mut cache = info::Recent::default();
    let key = |n| TrackId::parse(format!("sample{n:05}")).unwrap();
    for i in 0..8 {
        cache.insert(key(i), i);
    }
    cache.insert(key(0), 42);
    cache.insert(key(8), 8);
    assert_eq!(cache.get(&key(1)), None);
    assert_eq!(cache.get(&key(2)), Some(&2));
    assert_eq!(cache.take(&key(0)), Some(42));
    assert_eq!(cache.get(&key(0)), None);
}

// Exercise the two background reads in the first-hour quota estimate.
// Foreground pagination and OAuth channel checks are accounted for separately.
#[tokio::test(start_paused = true)]
async fn first_hour_background_reads_with_comments_closed() {
    for (warm, public, seconds_per_song, expected_comments) in [
        (false, true, 240, 15),
        (true, true, 240, 15),
        (true, false, 240, 0),
        (true, true, 60, 60),
    ] {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let mut library = Library::default();
        library.cache = Some(cache::Cache::open(&path, [1; 32]).unwrap());
        let mut app = App::music(Config::default(), true);
        app.resize(120, 35);
        if public {
            app.enable_public_comments();
        }
        let mut account = Fake::default();
        account
            .refreshes
            .get_mut()
            .extend((0..2).map(|_| Reply(Source::Playlists, None, Ok(LISTS))));
        let root = Read::default().parse(LISTS).unwrap();
        let entries = Page {
            source: Source::Entries(root.rows[0].playlist.clone().unwrap()),
            rows: (0..250)
                .map(|i| Row {
                    entry: Some(format!("entry_{i}")),
                    title: format!("Track {i}"),
                    track: TrackId::parse(format!("sample{i:05}")),
                    ..Row::default()
                })
                .collect(),
            next: None,
        };
        let mut refresh = sync::Refresh::default();
        refresh.collection = !warm;
        for (page, parent) in [(root, None), (entries, Some(0))] {
            let display = if warm {
                library
                    .cache
                    .as_mut()
                    .unwrap()
                    .record(&page.source, page.rows.into());
                library.restore(&page.source, parent)
            } else {
                library.store(page, parent)
            };
            app.show_music(display.unwrap());
        }
        app.play_music(1);
        assert_eq!(app.player.queue().len(), 250);
        let mut thread = comments::Thread::default();
        let mut preload = preload::Preload::default();
        let start = Instant::now();
        for second in 0..3600 {
            tokio::time::sleep_until(start + Duration::from_secs(second)).await;
            if second % seconds_per_song == 0 {
                app.player.play((second / seconds_per_song) as usize);
                app.player.status = AudioStatus::Playing;
            }
            app.player.seconds = (second % seconds_per_song) as u32;
            assert!(app.comments_target().is_none());
            let plan = Info::for_player(&app.player, true);
            thread.sync(&mut app, &library, &account, plan.comments);
            refresh.schedule(&app, &library, &account);
            if let Ok(Some(result)) =
                tokio::time::timeout(Duration::from_millis(10), refresh.next()).await
            {
                refresh
                    .complete(result, &mut library, &mut app, &mut preload)
                    .unwrap();
            }
            if let Ok(result) =
                tokio::time::timeout(Duration::from_millis(500), thread.next()).await
            {
                thread.complete(&mut app, result).unwrap();
            }
        }
        assert_eq!(account.comment_reads.get(), expected_comments);
        let background_checks = 2 - account.refreshes.borrow().len();
        assert_eq!(background_checks, if warm { 2 } else { 1 });
    }
}
