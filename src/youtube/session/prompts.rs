use super::*;
use crossterm::event::{MouseButton, MouseEventKind};
use futures_util::stream;
use vibes::{
    app::mouse::Feedback,
    ui::startup::{self, Access, Interaction, Target},
};

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    pub(super) async fn wait<T>(
        &mut self,
        title: &str,
        lines: &[&str],
        work: impl Future<Output = Result<T, Error>>,
    ) -> Result<Option<T>, Error> {
        tokio::select! {
            result = self.choose(title,lines,&[QUIT]) => result.map(|_|None),
            value = work => value.map(Some),
        }
    }

    pub(super) async fn choose(
        &mut self,
        title: &str,
        lines: &[&str],
        choices: &[(Action, &str)],
    ) -> Result<Action, Error> {
        self.interact(title, lines, choices, None, stream::pending())
            .await
    }

    pub(super) async fn during_startup<T>(
        &mut self,
        stage: Stage<'_>,
        work: impl Future<Output = Result<T, Error>>,
    ) -> Result<Option<T>, Error> {
        tokio::select! {
            result = self.startup(stage) => result.map(|_|None),
            value = work => value.map(Some),
        }
    }

    pub(super) async fn startup(&mut self, stage: Stage<'_>) -> Result<Action, Error> {
        self.interact("", &[], &[], Some(stage), stream::pending())
            .await
    }

    pub(super) async fn browser(
        &mut self,
        link: &str,
        launch: impl Future<Output = bool>,
        redirected: &tokio::sync::Notify,
    ) -> Result<Action, Error> {
        // A successful desktop request doesn't guarantee a browser visit.
        // Offer the same link after a short grace period or immediately on failure.
        let fallback = async {
            if launch.await {
                tokio::time::sleep(Duration::from_secs(4)).await;
            }
            Stage::Manual(link)
        };
        // The redirect consumes the link. Retire it even during a quit dialog.
        let updates = stream::once(fallback)
            .chain(stream::pending())
            .take_until(redirected.notified())
            .chain(stream::iter([Stage::Browser]));
        self.interact(
            "",
            &[],
            &[],
            Some(Stage::Launching),
            std::pin::pin!(updates),
        )
        .await
    }

    async fn interact<'s>(
        &mut self,
        title: &str,
        lines: &[&str],
        choices: &[(Action, &str)],
        mut stage: Option<Stage<'s>>,
        mut updates: impl Stream<Item = Stage<'s>> + Unpin,
    ) -> Result<Action, Error> {
        let keys = &self.config.keys;
        let access = Access {
            private_audio: self.authorized_audio,
            comments: self.comments,
            cache: self.cache_client.is_some(),
            remember: self.remember,
        };
        let mut detail = None;
        let graphics = self.guard.as_deref().is_some_and(Guard::graphics_enabled);
        let mut controls = None;
        let mut interaction = Interaction::default();
        let confirm = hints(&self.config, &[(Open, "Quit"), (Cancel, "Back")]);
        let hints = hints(&self.config, choices);
        let mut confirming = false;
        let mut prefix: Option<(String, Instant)> = None;
        let mut dirty = true;
        let mut visible = false;
        loop {
            if dirty {
                let _frame = begin_frame().map_err(|_| Failure::Worker)?;
                controls = None;
                self.screen
                    .draw(|frame| {
                        if !confirming && let Some(stage) = stage {
                            if let Some(page) = detail {
                                visible = startup::details(
                                    frame.buffer_mut(),
                                    &self.config,
                                    self.mono,
                                    access,
                                    page,
                                );
                            } else {
                                controls = startup::draw(
                                    frame.buffer_mut(),
                                    &self.config,
                                    self.mono,
                                    graphics,
                                    access,
                                    stage,
                                    &interaction,
                                );
                                visible = controls.is_some();
                            }
                            return;
                        }
                        visible = vibes::ui::login(
                            frame.buffer_mut(),
                            &self.config,
                            self.mono,
                            if confirming { "Quit vibes?" } else { title },
                            if confirming {
                                &["Close this session?"]
                            } else {
                                lines
                            },
                            if confirming { &confirm } else { &hints },
                            None,
                        );
                    })
                    .map_err(|_| Failure::Draw)?;
                if let Some(guard) = &mut self.guard {
                    guard
                        .surfaces(controls.as_ref().map(|c| c.surfaces).unwrap_or_default())
                        .map_err(|_| Failure::Graphics)?;
                }
                dirty = false;
            }
            // Only the player loop may change tracks or start another stream.
            // Keep a single owner of input throughout nested confirmations.
            let event = tokio::select! {
                biased;
                Some(next) = updates.next() => {
                    stage = Some(next);
                    dirty = true;
                    continue;
                }
                event = self.events.next() => event.transpose().map_err(|_| Failure::Input)?,
                () = async {
                    match self.active.as_mut() {
                        Some(active) => active.hold_update().await,
                        None => std::future::pending().await,
                    }
                } => continue,
            };
            match event {
                None => return Ok(Quit),
                Some(Event::Resize(..)) => {
                    if let Some(guard) = &mut self.guard {
                        guard.invalidate_edges();
                    }
                    interaction.pointer = Feedback::Idle;
                    dirty = true;
                    prefix = None;
                }
                Some(Event::Mouse(mouse)) if self.config.ui.mouse && controls.is_some() => {
                    let hit = controls
                        .as_ref()
                        .and_then(|c| c.hit((mouse.column, mouse.row).into()));
                    let pressed = interaction.pointer;
                    dirty = interaction.pointer.update(mouse.kind, hit);
                    if mouse.kind == MouseEventKind::Up(MouseButton::Left)
                        && let Some(target) = hit
                        && pressed == Feedback::Pressed(target)
                    {
                        detail = Some(match target {
                            Target::Terms => 0,
                            Target::Details(i) => i,
                            Target::Accept => return Ok(Open),
                            Target::Exit => return Ok(Cancel),
                        });
                        interaction = Interaction::default();
                        prefix = None;
                    }
                }
                Some(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                    dirty = interaction.pointer != Feedback::Idle;
                    interaction.pointer = Feedback::Idle;
                    let Some(mut seq) = chord(key) else { continue };
                    if keys.find(&seq) == Some(Quit) {
                        prefix = None;
                    }
                    if let Some((first, _)) = prefix
                        .take()
                        .filter(|(_, t)| t.elapsed() < Duration::from_millis(1500))
                    {
                        if keys.find(&seq) == Some(Cancel) {
                            continue;
                        }
                        seq = format!("{first} {seq}");
                    } else if !keys.continuations(&seq).is_empty() {
                        prefix = Some((seq, Instant::now()));
                        continue;
                    }
                    if let Some(action) = keys.find(&seq) {
                        if confirming {
                            if action == Open && visible {
                                return Ok(Quit);
                            }
                            if action == Cancel {
                                confirming = false;
                                dirty = true;
                            }
                        } else if action == Quit {
                            confirming = true;
                            dirty = true;
                        } else if let Some(page) = detail {
                            detail = match action {
                                Cancel | Help => None,
                                Down | Focus => Some((page + 1) % 3),
                                Up | PrevFocus => Some((page + 2) % 3),
                                _ => continue,
                            };
                            dirty = true;
                        } else if visible
                            && action == Help
                            && matches!(stage, Some(Stage::Consent { .. }))
                        {
                            detail = Some(0);
                            dirty = true;
                        } else if let Some(c) = &controls
                            && matches!(stage, Some(Stage::Consent { .. } | Stage::Retry(_)))
                            && matches!(action, Focus | PrevFocus | Open)
                        {
                            if action == Open {
                                match interaction.focus.unwrap_or(Target::Accept) {
                                    Target::Accept => return Ok(Open),
                                    Target::Exit => return Ok(Cancel),
                                    Target::Details(i) => detail = Some(i),
                                    Target::Terms => detail = Some(0),
                                }
                            } else {
                                interaction.focus =
                                    Some(c.step(interaction.focus, action == PrevFocus));
                            }
                            dirty = true;
                        } else if action == Cancel
                            || visible && choices.iter().any(|(a, _)| *a == action)
                        {
                            return Ok(action);
                        }
                    }
                }
                _ => (),
            }
        }
    }
}
