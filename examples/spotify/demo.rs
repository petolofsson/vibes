//! A deterministic controller. It cannot reach the network or an audio backend.
use super::{
    Result,
    terminal::{Page, Ui},
};
use vibes::{
    actions::Action::{self, *},
    config::Config,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    title: &'static str,
    artist: &'static str,
    album: &'static str,
}

const SONGS: [Track; 6] = [
    Track {
        title: "Blue Hour",
        artist: "June Arcade",
        album: "Daybreak",
    },
    Track {
        title: "Streetlights",
        artist: "June Arcade",
        album: "Daybreak",
    },
    Track {
        title: "Glass Piano",
        artist: "Café Atlas",
        album: "Cloud Forms",
    },
    Track {
        title: "One More Mile",
        artist: "Day Parade",
        album: "After the Rain",
    },
    Track {
        title: "風の色",
        artist: "Café Atlas",
        album: "Cloud Forms",
    },
    Track {
        title: "Soft Landing",
        artist: "Day Parade",
        album: "After the Rain",
    },
];
const LISTS: [(&str, &[usize]); 3] = [
    ("Night train", &[0, 1, 3, 5]),
    ("Piano by the window", &[2, 4, 0]),
    ("Quiet mornings", &[]),
];

struct Tracks {
    title: String,
    items: Vec<Track>,
    cursor: usize,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Device {
    #[default]
    Desktop,
    Soloist,
    Offline,
}
impl Device {
    const CHOICES: [Self; 3] = [Self::Desktop, Self::Soloist, Self::Offline];
    fn name(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Soloist => "Soloist",
            Self::Offline => "Disconnected",
        }
    }
}

struct Playback {
    queue: Vec<Track>,
    current: usize,
    paused: bool,
}

#[derive(Default)]
struct Demo {
    playlist: usize,
    tracks: Option<Tracks>,
    device: Device,
    picker: Option<usize>,
    player: Option<Playback>,
    notice: &'static str,
}

impl Demo {
    fn search(&mut self, query: &str) {
        let term = query.trim().to_lowercase();
        let items = SONGS
            .into_iter()
            .filter(|t| {
                [t.title, t.artist, t.album]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&term))
            })
            .collect();
        self.tracks = Some(Tracks {
            title: format!("Find  {}", query.trim()),
            items,
            cursor: 0,
        });
        self.notice = "";
    }

    fn open(&mut self) {
        let Some(tracks) = &self.tracks else {
            let (title, indices) = LISTS[self.playlist];
            self.tracks = Some(Tracks {
                title: title.into(),
                items: indices.iter().map(|&i| SONGS[i]).collect(),
                cursor: 0,
            });
            return;
        };
        if tracks.items.is_empty() {
            return;
        }
        if self.device == Device::Offline {
            self.notice = "Choose a connected device, then select the track again.";
            self.picker = Some(0);
            return;
        }
        self.player = Some(Playback {
            queue: tracks.items.clone(),
            current: tracks.cursor,
            paused: false,
        });
    }

    fn act(&mut self, action: Action) {
        self.notice = "";
        if let Some(row) = &mut self.picker {
            match action {
                Down => *row = (*row + 1).min(Device::CHOICES.len() - 1),
                Up => *row = row.saturating_sub(1),
                Open => {
                    let device = Device::CHOICES[*row];
                    if device != self.device {
                        self.device = device;
                        self.player = None;
                        self.notice = "Device changed. Select a track to start.";
                    }
                    self.picker = None;
                }
                Cancel | PrevFocus | Browse => self.picker = None,
                _ => (),
            }
            return;
        }
        match action {
            PrevFocus | Browse => {
                self.picker = Device::CHOICES.iter().position(|&d| d == self.device)
            }
            Cancel | Playlists => self.tracks = None,
            Up | Down | First | Last => {
                let (cursor, len) = match &mut self.tracks {
                    Some(t) => (&mut t.cursor, t.items.len()),
                    None => (&mut self.playlist, LISTS.len()),
                };
                *cursor = match action {
                    Up => cursor.saturating_sub(1),
                    First => 0,
                    Last => len.saturating_sub(1),
                    _ => (*cursor + 1).min(len.saturating_sub(1)),
                };
            }
            Open => self.open(),
            Pause if self.player.is_none() => self.open(),
            Pause | Next | Previous => {
                if let Some(p) = &mut self.player {
                    match action {
                        Pause => p.paused = !p.paused,
                        Next if p.current + 1 < p.queue.len() => p.current += 1,
                        Previous if p.current > 0 => p.current -= 1,
                        _ => self.notice = "End of this selection.",
                    }
                }
            }
            _ => (),
        }
    }

    fn page(&self, config: &Config) -> Page {
        let key = |a| config.format_key(config.keys.key(a));
        let mut page = Page::new(
            "Spotify  /  Offline simulation",
            &[],
            &[
                (Open, "Select"),
                (Filter, "Filter"),
                (PrevFocus, "Devices"),
                (Cancel, "Back"),
                (Quit, "Quit"),
            ],
        );
        if let Some(cursor) = self.picker {
            page.lines.push("Simulated devices".into());
            for (i, d) in Device::CHOICES.iter().enumerate() {
                let current = if self.device == *d { " (current)" } else { "" };
                page.row(&format!("{}{current}", d.name()), i == cursor);
            }
            page.hints = vec![(Open, "Choose"), (Cancel, "Back"), (Quit, "Quit")];
        } else if let Some(list) = &self.tracks {
            page.lines.push(list.title.clone());
            if list.items.is_empty() {
                page.lines
                    .push("  No tracks here. Try another playlist or search.".into())
            }
            for (i, t) in list.items.iter().enumerate() {
                let playing = self
                    .player
                    .as_ref()
                    .is_some_and(|p| p.queue[p.current] == *t);
                page.row(
                    &format!(
                        "{}  {}  /  {}  /  {}",
                        if playing { "*" } else { " " },
                        t.title,
                        t.artist,
                        t.album
                    ),
                    i == list.cursor,
                );
            }
            page.hints[0].1 = "Play";
        } else {
            page.lines.push("Playlists".into());
            for (i, (title, items)) in LISTS.iter().enumerate() {
                page.row(
                    &format!("{title:<32} {} tracks", items.len()),
                    i == self.playlist,
                );
            }
        }
        page.lines.push(String::new());
        page.lines.push(format!(
            "{}    /    Fictional library, no sound",
            self.device.name()
        ));
        if let Some(p) = &self.player {
            page.lines.push(format!(
                "{}    {}  /  {}",
                if p.paused { "Paused" } else { "Playing" },
                p.queue[p.current].title,
                p.queue[p.current].artist
            ));
        } else {
            page.lines
                .push("Select a playlist or search for piano.".into());
        }
        if self.picker.is_none() {
            page.lines.push(format!(
                "{} Pause / resume    {} Previous    {} Next",
                key(Pause),
                key(Previous),
                key(Next)
            ));
        }
        page.lines.push(self.notice.into());
        page
    }
}

pub async fn run(ui: &mut Ui) -> Result<()> {
    let mut demo = Demo::default();
    loop {
        let action = ui.action(&demo.page(&ui.config)).await?;
        if action == Filter && demo.picker.is_none() {
            if let Some(query) = ui.edit(false).await? {
                demo.search(&query);
            }
        } else if action == Cancel && demo.picker.is_none() && demo.tracks.is_none() {
            return Ok(());
        } else {
            demo.act(action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_leaves_queue_and_library_selection_alone() {
        let mut demo = Demo::default();
        for action in [Down, Open, Open, Pause] {
            demo.act(action)
        }
        demo.search("CAFÉ");
        assert_eq!(demo.tracks.as_ref().unwrap().items.len(), 2);
        demo.act(Next);
        let player = demo.player.as_ref().unwrap();
        assert_eq!(player.queue[player.current], SONGS[4]);
        assert!(player.paused);
        demo.act(Cancel);
        assert_eq!(demo.playlist, 1);
        demo.act(Down);
        demo.act(Open);
        demo.act(Open);
        assert!(demo.tracks.as_ref().unwrap().items.is_empty());
        assert_eq!(demo.player.as_ref().unwrap().current, 1);
    }

    #[test]
    fn reconnect_never_autoplays() {
        let mut demo = Demo::default();
        for action in [Open, Open, PrevFocus, Down, Down, Open, Open] {
            demo.act(action)
        }
        assert!(demo.player.is_none());
        assert!(demo.picker.is_some());
        demo.act(Down);
        demo.act(Open);
        assert!(demo.device == Device::Soloist);
        assert!(demo.player.is_none());
        demo.act(Open);
        assert!(demo.player.is_some());
    }
}
