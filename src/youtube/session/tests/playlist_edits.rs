use super::*;
use crate::youtube::library::Library;
use vibes::app::{App, music::MusicRequest};

const EMPTY: &[u8] = br#"{"items":[]}"#;
const EXISTING: &[u8] = br#"{"items":[{"id":"old","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}]}"#;

async fn fixture() -> (App, Library, Fake) {
    let mut account = songs(0);
    let mut library = Library::default();
    let mut app = App::music(Config::default(), true);
    app.enable_public_comments();
    app.show_music(
        library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap(),
    );
    let page = account.read(library.entries(0, 0).unwrap()).await.unwrap();
    app.show_music(library.store(page, Some(0)).unwrap());
    let query = library.entries(0, 1).unwrap();
    // A cached empty list must never suppress a duplicate check.
    library.store(query.parse(EMPTY).unwrap(), Some(0)).unwrap();
    (app, library, account)
}

fn add(tracks: Vec<u16>) -> MusicRequest {
    MusicRequest::Add {
        collection: 0,
        index: 1,
        tracks,
        from_playback: false,
    }
}

#[tokio::test]
async fn stale_or_read_only_targets_cannot_write() {
    let (mut app, mut library, mut account) = fixture().await;
    let config = Config::default();
    let mut ui = prompt(&config, []);
    let loading = loading::Loading::default();
    ui.add_to_playlist(add(vec![1]), &mut app, &mut library, &loading, &mut account)
        .await
        .unwrap();
    assert!(app.notice.contains("Read-only"));
    ui.comments = true;
    account
        .replies
        .push_back(Reply(Source::Playlists, None, Ok(EMPTY)));
    ui.add_to_playlist(add(vec![1]), &mut app, &mut library, &loading, &mut account)
        .await
        .unwrap();
    assert!(app.notice.contains("changed"));
    assert!(account.inserted.is_empty());
}

#[tokio::test]
async fn duplicate_on_later_page_requires_explicit_override_and_respects_remaps() {
    for confirmed in [false, true] {
        let (mut app, mut library, mut account) = fixture().await;
        let config = Config::parse("schema_version=1\n[keys]\nadd_to_playlist='F3'").unwrap();
        let mut ui = prompt(&config, [Enter, if confirmed { F(3) } else { Esc }]);
        ui.comments = true;
        let source = library.entries(0, 1).unwrap().source;
        account.replies = [
            Reply(Source::Playlists, None, Ok(LISTS)),
            Reply(
                source.clone(),
                None,
                Ok(br#"{"items":[],"nextPageToken":"next"}"#),
            ),
            Reply(source.clone(), Some("next"), Ok(EXISTING)),
        ]
        .into();
        ui.add_to_playlist(
            add(vec![1, 1]),
            &mut app,
            &mut library,
            &loading::Loading::default(),
            &mut account,
        )
        .await
        .unwrap();
        assert_eq!(account.inserted.len(), usize::from(confirmed));
        if confirmed {
            assert_eq!(library.cached(&source).unwrap().rows.len(), 2);
            assert!(app.notice.contains("Saved 1"));
        } else {
            let frame = rendered(ui.screen.backend());
            for label in [
                "Already in",
                "Test channel",
                "Morning",
                "Same title",
                "Add again",
            ] {
                assert!(frame.contains(label), "{frame}");
            }
            assert!(!frame.contains("PRIVATE-ID"));
        }
    }
}

#[tokio::test]
async fn mixed_selection_skips_duplicates_and_failure_never_replays_or_claims_success() {
    for (entries, failure) in [(EXISTING, None), (EMPTY, Some(2)), (EMPTY, Some(1))] {
        let (mut app, mut library, mut account) = fixture().await;
        let config = Config::default();
        let mut ui = prompt(&config, [Enter]);
        ui.comments = true;
        let source = library.entries(0, 1).unwrap().source;
        account.replies = [
            Reply(Source::Playlists, None, Ok(LISTS)),
            Reply(source.clone(), None, Ok(entries)),
        ]
        .into();
        account.insert_failure = failure;
        ui.add_to_playlist(
            add(vec![1, 1, 3]),
            &mut app,
            &mut library,
            &loading::Loading::default(),
            &mut account,
        )
        .await
        .unwrap();
        assert_eq!(account.inserted.len(), failure.unwrap_or(1));
        assert!(
            account
                .inserted
                .iter()
                .all(|(list, _)| Source::Entries(list.clone()) == source)
        );
        let rows = library.cached(&source).unwrap().rows.len();
        if let Some(at) = failure {
            assert_eq!(rows, at - 1);
            assert!(app.notice.contains("before retrying"));
        } else {
            assert_eq!(account.inserted[0].1.as_str(), "bZ03x-_9876");
            assert_eq!(rows, 2);
        }
    }
}

#[tokio::test]
async fn confirmation_needs_a_full_click_on_the_same_button() {
    use crossterm::event::{
        MouseButton::Left,
        MouseEvent,
        MouseEventKind::{Down, Up},
    };
    let config = Config::default();
    let click = |kind, column| {
        (
            0,
            Event::Mouse(MouseEvent {
                kind,
                column,
                row: 16,
                modifiers: KeyModifiers::NONE,
            }),
        )
    };
    let mut ui = timed_events(
        &config,
        [
            click(Up(Left), 8),
            click(Down(Left), 8),
            click(Up(Left), 60),
            (0, Event::Key(Esc.into())),
            click(Down(Left), 8),
            click(Up(Left), 8),
        ],
    );
    for expected in [Cancel, Open] {
        assert_eq!(
            ui.confirm_playlist("Save?", &["Track"], (Open, "Save"))
                .await,
            Ok(expected)
        );
    }
}

#[tokio::test]
async fn stopping_a_write_keeps_the_session_and_never_resends() {
    let (mut app, mut library, mut account) = fixture().await;
    let config = Config::default();
    let mut ui = prompt(&config, [Enter, Esc]);
    ui.comments = true;
    let source = library.entries(0, 1).unwrap().source;
    account.replies = [
        Reply(Source::Playlists, None, Ok(LISTS)),
        Reply(source.clone(), None, Ok(EMPTY)),
    ]
    .into();
    account.insert_stall = true;
    let exit = ui
        .add_to_playlist(
            add(vec![1, 3]),
            &mut app,
            &mut library,
            &loading::Loading::default(),
            &mut account,
        )
        .await
        .unwrap();
    assert_eq!(exit, None);
    assert_eq!(account.inserted.len(), 1);
    assert!(app.notice.contains("before retrying"));
    assert!(library.cached(&source).unwrap().rows.is_empty());
}

#[tokio::test]
async fn small_window_requires_a_visible_review_before_saving() {
    let mut config = Config::default();
    config.ui.plain = true;
    for (width, expected) in [(40, Open), (39, Cancel)] {
        let mut ui = prompt(&config, [Enter, Esc]);
        ui.screen = Terminal::new(TestBackend::new(width, 10)).unwrap();
        ui.mono = true;
        let result = ui
            .confirm_playlist(
                "Save to YouTube Music?",
                &[
                    "Channel    Test channel",
                    "Playlist   Morning",
                    "Song       Example",
                    "Saves to your YouTube playlist.",
                ],
                (Open, "Save"),
            )
            .await;
        assert_eq!(result, Ok(expected));
    }
}

const COPIES: &[u8] = br#"{"items":[
    {"id":"one","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}},
    {"id":"two","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}},
    {"id":"three","snippet":{"title":"Next","resourceId":{"kind":"youtube#video","videoId":"bZ03x-_9876"}}}
]}"#;

async fn removal_fixture(fresh: &'static [u8]) -> (App, Library, Fake) {
    let mut account = songs(0);
    let mut library = Library::default();
    let mut app = App::music(Config::default(), true);
    app.enable_public_comments();
    app.resize(120, 35);
    app.show_music(
        library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap(),
    );
    let query = library.entries(0, 0).unwrap();
    app.show_music(
        library
            .store(query.clone().parse(COPIES).unwrap(), Some(0))
            .unwrap(),
    );
    app.play_music(2);
    app.input(KeyEvent::from(Down), 0);
    account.replies = [
        Reply(Source::Playlists, None, Ok(LISTS)),
        Reply(query.source, None, Ok(fresh)),
    ]
    .into();
    (app, library, account)
}

const SECOND: MusicRequest = MusicRequest::RemoveEntry { page: 1, track: 2 };

#[tokio::test]
async fn playlist_removal_confirms_one_copy_even_during_playback() {
    use vibes::provider::Item;
    for confirmed in [false, true] {
        let (mut app, mut library, mut account) = removal_fixture(COPIES).await;
        let queue = app.player.queue().to_vec();
        let intent = app.player.intent();
        let config = Config::parse("schema_version=1\n[keys]\nremove='F3'").unwrap();
        let mut ui = prompt(&config, [Enter, if confirmed { F(3) } else { Esc }]);
        ui.comments = true;
        ui.remove_from_playlist(
            SECOND,
            &mut app,
            &mut library,
            &loading::Loading::default(),
            &mut account,
        )
        .await
        .unwrap();
        assert_eq!(app.player.intent(), intent);
        assert_eq!(app.player.queue(), queue);
        let rows = &app.music_page().unwrap().rows;
        if confirmed {
            assert_eq!(account.deleted, ["two"]);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].item, Item::Track(1));
            assert_eq!(app.view().selected(), Some(Item::Track(3)));
            assert_eq!(library.display(1).unwrap().rows.len(), 2);
            assert!(app.notice.contains("Removed"));
        } else {
            assert!(account.deleted.is_empty());
            assert_eq!(rows.len(), 3);
            let frame = rendered(ui.screen.backend());
            for label in [
                "Test channel",
                "First Light",
                "2 of 3",
                "Queue unchanged",
                "Remove",
                "F3",
            ] {
                assert!(frame.contains(label), "{frame}");
            }
        }
    }
}

#[tokio::test]
async fn playlist_removal_refuses_stale_or_read_only_rows_and_never_retries() {
    let config = Config::default();
    for case in [
        "readonly",
        "selection",
        "playlist",
        "missing",
        "replaced",
        "network",
        "denied",
    ] {
        let fresh=match case {
            "missing"=>EXISTING,
            "replaced"=>br#"{"items":[{"id":"two","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"bZ03x-_9876"}}}]}"#,
            _=>COPIES,
        };
        let (mut app, mut library, mut account) = removal_fixture(fresh).await;
        let mut ui = prompt(&config, [Char('\x04')]);
        ui.comments = case != "readonly";
        match case {
            "selection" => app.input(KeyEvent::from(Down), 1),
            "playlist" => account.replies = [Reply(Source::Playlists, None, Ok(EMPTY))].into(),
            "network" => account.delete_failure = Some(Error::Network),
            "denied" => account.delete_failure = Some(Error::Forbidden),
            _ => {}
        }
        ui.remove_from_playlist(
            SECOND,
            &mut app,
            &mut library,
            &loading::Loading::default(),
            &mut account,
        )
        .await
        .unwrap();
        if matches!(case, "network" | "denied") {
            assert_eq!(account.deleted, ["two"]);
            assert_eq!(app.music_page().unwrap().rows.len(), 3);
            assert!(!app.notice.starts_with("Removed"));
        } else {
            assert!(account.deleted.is_empty(), "{case}");
        }
    }
}
