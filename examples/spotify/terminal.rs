//! Reuse the player’s safe prompt renderer, key registry and config, with no player state.
use super::{Result, Stop};
use crossterm::{
    cursor::Show,
    event::{
        DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyCode, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use futures_util::StreamExt;
use ratatui::{DefaultTerminal, Terminal, backend::CrosstermBackend};
use std::{
    io::stdout,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use vibes::{
    actions::{
        Action::{self, *},
        chord,
    },
    config::Config,
};
use zeroize::Zeroizing;

pub struct Page {
    pub title: &'static str,
    pub lines: Vec<String>,
    pub selected: Option<usize>,
    pub hints: Vec<(Action, &'static str)>,
}

impl Page {
    pub fn new(title: &'static str, lines: &[&str], hints: &[(Action, &'static str)]) -> Self {
        Self {
            title,
            lines: lines.iter().map(|s| s.to_string()).collect(),
            selected: None,
            hints: hints.to_vec(),
        }
    }

    pub fn row(&mut self, label: &str, selected: bool) {
        if selected {
            self.selected = Some(self.lines.len());
        }
        self.lines
            .push(format!("{} {label}", if selected { ">" } else { " " }));
    }

    pub fn draw(&self, buf: &mut ratatui::buffer::Buffer, config: &Config, mono: bool) -> bool {
        let hints: Vec<_> = self
            .hints
            .iter()
            .map(|(a, label)| format!("{} {label}", config.format_key(config.keys.key(*a))))
            .collect();
        let lines: Vec<_> = self.lines.iter().map(String::as_str).collect();
        vibes::ui::login(buf, config, mono, self.title, &lines, &hints, self.selected)
    }
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            stdout(),
            crossterm::event::DisableMouseCapture,
            DisableBracketedPaste,
            Show,
            LeaveAlternateScreen
        );
    }
}

pub struct Ui {
    pub config: Config,
    pub(super) screen: DefaultTerminal,
    pub(super) events: EventStream,
    pub(super) mono: bool,
    _guard: Guard,
}

impl Ui {
    pub fn new(config: Config) -> Result<Self> {
        std::panic::set_hook(Box::new(|_| {
            drop(Guard);
            eprintln!("Unexpected failure. Session closed.");
            std::process::exit(1);
        }));
        enable_raw_mode()?;
        let guard = Guard;
        execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
        Ok(Self {
            config,
            screen: Terminal::new(CrosstermBackend::new(stdout()))?,
            events: EventStream::new(),
            mono: std::env::var_os("NO_COLOR").is_some(),
            _guard: guard,
        })
    }

    fn draw(&mut self, page: &Page) -> Result<bool> {
        let mut visible = false;
        self.screen
            .draw(|frame| visible = page.draw(frame.buffer_mut(), &self.config, self.mono))?;
        Ok(visible)
    }

    async fn event(&mut self) -> Result<Event> {
        loop {
            let event = self.events.next().await.ok_or(Stop::Terminal)??;
            if let Event::Key(k) = event {
                if k.kind != KeyEventKind::Press {
                    continue;
                }
                if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                    return Err(Stop::Interrupt);
                }
            }
            return Ok(event);
        }
    }

    pub async fn action(&mut self, page: &Page) -> Result<Action> {
        let mut visible = self.draw(page)?;
        let mut prefix: Option<(String, Instant)> = None;
        loop {
            match self.event().await? {
                Event::Resize(..) => {
                    visible = self.draw(page)?;
                    prefix = None;
                }
                Event::Key(k) => {
                    // A key can beat the resize event. Never authorize against
                    // a prompt drawn for a different terminal size.
                    if self.screen.size()? != self.screen.get_frame().area().as_size() {
                        visible = self.draw(page)?;
                        prefix = None;
                        continue;
                    }
                    let Some(mut seq) = chord(k) else { continue };
                    let keys = &self.config.keys;
                    if let Some((first, _)) = prefix
                        .take()
                        .filter(|(_, t)| t.elapsed() < Duration::from_millis(1500))
                    {
                        if seq == "Esc" {
                            continue;
                        }
                        seq = format!("{first} {seq}");
                    } else if !keys.continuations(&seq).is_empty() {
                        prefix = Some((seq, Instant::now()));
                        continue;
                    }
                    match keys.find(&seq) {
                        Some(Quit) => return Err(Stop::Close),
                        Some(Cancel) => return Ok(Cancel),
                        Some(action) if visible => return Ok(action),
                        _ => (),
                    }
                }
                _ => (),
            }
        }
    }

    pub async fn wait<T>(
        &mut self,
        page: Page,
        work: impl Future<Output = std::result::Result<T, vibes_spotify::Error>>,
    ) -> Result<T> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                result=&mut work=>return result.map_err(Stop::from),
                key=self.action(&page)=>if key?==Cancel {return Err(Stop::Close)},
            }
        }
    }

    // Only the ID field accepts bracketed paste. Neither paste nor a submit
    // here can approve the subsequent consent prompt.
    pub async fn edit(&mut self, client_id: bool) -> Result<Option<Zeroizing<String>>> {
        let mut text = Zeroizing::new(String::new());
        let mut invalid = false;
        loop {
            let mut page = if client_id {
                Page::new(
                    "Spotify  /  Live check",
                    &[
                        "Paste the public Client ID from your Web API app.",
                        "Keep your client secret and Soloist key out of this window.",
                        "",
                    ],
                    &[],
                )
            } else {
                Page::new(
                    "Spotify  /  Offline search",
                    &["Find a fictional track by title, artist or album.", ""],
                    &[],
                )
            };
            page.lines.push(if client_id {
                format!("  {} / 32 characters", text.len())
            } else {
                format!("  {}_", text.as_str())
            });
            page.lines.push(
                if invalid {
                    "Check the input and keep typing, or use Backspace."
                } else {
                    ""
                }
                .into(),
            );
            page.lines.push("Enter  Continue     Esc  Cancel".into());
            let visible = self.draw(&page)?;
            match self.event().await? {
                Event::Paste(value) if visible && client_id => {
                    let value = Zeroizing::new(value);
                    invalid = !valid_id(value.trim());
                    if !invalid {
                        text = Zeroizing::new(value.trim().to_owned());
                    }
                }
                Event::Key(k) if k.code == KeyCode::Esc => return Ok(None),
                Event::Key(k) if visible && (k.modifiers - KeyModifiers::SHIFT).is_empty() => {
                    match k.code {
                        KeyCode::Enter
                            if !invalid
                                && !text.trim().is_empty()
                                && (!client_id || valid_id(&text)) =>
                        {
                            return Ok(Some(text));
                        }
                        KeyCode::Enter => invalid = true,
                        KeyCode::Backspace => {
                            if let Some((i, _)) = text.grapheme_indices(true).next_back() {
                                text.truncate(i);
                            }
                            invalid = false;
                        }
                        KeyCode::Char(c) => {
                            text.push(c);
                            invalid = (client_id && (!c.is_ascii_hexdigit() || text.len() > 32))
                                || text.len() > 240
                                || text.width() > 60
                                || vibes::clean(&text) != *text;
                            if invalid {
                                text.pop();
                            }
                        }
                        _ => (),
                    }
                }
                _ => (),
            }
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
