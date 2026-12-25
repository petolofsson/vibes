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
        self.interact(title, lines, choices, false, None, stream::pending())
            .await
    }

    pub(super) async fn confirm_playlist(
        &mut self,
        title: &str,
        lines: &[&str],
        edit: (Action, &str),
    ) -> Result<Action, Error> {
        self.interact(
            title,
            lines,
            &[edit, (Cancel, "Cancel")],
            true,
            None,
            stream::pending(),
        )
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
        self.interact("", &[], &[], false, Some(stage), stream::pending())
            .await
    }

    pub(super) async fn browser<T>(
        &mut self,
        link: &str,
        launch: impl Future<Output = Option<T>>,
        redirected: &tokio::sync::Notify,
        focus: impl Future<Output = ()>,
    ) -> Result<Action, Error> {
        // A successful desktop request doesn't guarantee a browser visit.
        // Offer the same link after a short grace period or immediately on failure.
        let fallback = async {
            // Keep the private redirect page alive until the browser visits,
            // the prompt closes or we switch to the manual link.
            if let Some(_launch) = launch.await {
                tokio::time::sleep(Duration::from_secs(4)).await;
            }
            Stage::Manual(link)
        };
        // The redirect consumes the link. Retire it even during a quit dialog.
        let updates = stream::once(fallback)
            .chain(stream::pending())
            .take_until(redirected.notified())
            .chain(stream::iter([Stage::Browser]))
            .chain(stream::once(async {
                focus.await;
                std::future::pending().await
            }));
        self.interact(
            "",
            &[],
            &[],
            false,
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
        clickable: bool,
        mut stage: Option<Stage<'s>>,
        mut updates: impl Stream<Item = Stage<'s>> + Unpin,
    ) -> Result<Action, Error> {
        let keys = &self.config.keys;
        let mut access = Access {
            personal: self.music_home.is_some(),
            private_audio: self.authorized_audio,
            comments: self.comments,
            cache: self.cache_client.is_some(),
            remember: self.remember,
        };
        let mut detail = None;
        let mut part = 0;
        let mut pages = 0;
        let mut prompt = vibes::ui::PromptPage::default();
        let graphics = self.guard.as_deref().is_some_and(Guard::graphics_enabled);
        let mut controls = None;
        let mut interaction = Interaction::default();
        let confirm = hints(&self.config, &[(Open, "Quit"), (Cancel, "Back")]);
        let hints = hints(&self.config, choices);
        let mut confirming = false;
        let mut prefix: Option<(String, Instant)> = None;
        let mut dirty = true;
        let mut visible = false;
        let mut buttons = Vec::new();
        let mut pointer = Feedback::Idle;
        loop {
            if dirty {
                let _frame = begin_frame().map_err(|_| Failure::Worker)?;
                controls = None;
                buttons.clear();
                self.screen
                    .draw(|frame| {
                        if !confirming && let Some(stage) = stage {
                            if let Some(page) = detail {
                                pages = startup::details(
                                    frame.buffer_mut(),
                                    &self.config,
                                    self.mono,
                                    access,
                                    page,
                                    &mut part,
                                );
                                visible = pages > 0;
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
                        if clickable && !confirming {
                            let targets = vibes::ui::playlist_confirmation(
                                frame.buffer_mut(),
                                &self.config,
                                self.mono,
                                title,
                                lines,
                                &hints,
                            );
                            visible = targets.is_some();
                            if self.config.ui.mouse
                                && let Some(targets) = targets
                            {
                                buttons.extend(
                                    targets.into_iter().zip(choices.iter().map(|(a, _)| *a)),
                                );
                            }
                            return;
                        }
                        if !confirming {
                            visible = prompt.draw(
                                frame.buffer_mut(),
                                &self.config,
                                self.mono,
                                title,
                                lines,
                                &hints,
                            );
                            return;
                        }
                        visible = vibes::ui::login(
                            frame.buffer_mut(),
                            &self.config,
                            self.mono,
                            "Quit Vibes?",
                            &["Close this session?"],
                            &confirm,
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
                    // A page index at the previous width could skip unread lines.
                    prompt = vibes::ui::PromptPage::default();
                    if let Some(guard) = &mut self.guard {
                        guard.invalidate_edges();
                    }
                    interaction.pointer = Feedback::Idle;
                    dirty = true;
                    pointer = Feedback::Idle;
                    prefix = None;
                }
                Some(Event::Mouse(mouse))
                    if !confirming
                        && self.config.ui.mouse
                        && matches!(
                            mouse.kind,
                            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                        ) =>
                {
                    let forward = mouse.kind == MouseEventKind::ScrollDown;
                    if detail.is_some() {
                        part = if forward {
                            (part + 1).min(pages.saturating_sub(1))
                        } else {
                            part.saturating_sub(1)
                        };
                        dirty = true;
                    } else if let Some(c) = &controls {
                        dirty = c.scroll(&mut interaction, forward, false);
                    } else if stage.is_none() {
                        dirty = prompt.turn(forward);
                    }
                }
                Some(Event::Mouse(mouse)) if !buttons.is_empty() => {
                    let hit = buttons
                        .iter()
                        .find(|(rect, _)| rect.contains((mouse.column, mouse.row).into()))
                        .map(|(_, a)| *a);
                    let pressed = pointer;
                    pointer.update(mouse.kind, hit);
                    if mouse.kind == MouseEventKind::Up(MouseButton::Left)
                        && let Some(action) = hit
                        && pressed == Feedback::Pressed(action)
                    {
                        return Ok(action);
                    }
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
                            Target::Remember => {
                                access.remember = !access.remember;
                                interaction.focus = None;
                                prefix = None;
                                dirty = true;
                                continue;
                            }
                            Target::Terms => startup::PRIVACY,
                            Target::Details(i) => i,
                            Target::Accept => {
                                self.remember = access.remember;
                                return Ok(Open);
                            }
                            Target::Exit => return Ok(Cancel),
                        });
                        interaction.pointer = Feedback::Idle;
                        interaction.focus = None;
                        dirty = true;
                        prefix = None;
                    }
                }
                Some(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                    pointer = Feedback::Idle;
                    dirty = interaction.pointer != Feedback::Idle;
                    interaction.pointer = Feedback::Idle;
                    if let Some(action) = crate::terminal::prompt_action(keys, key, &mut prefix) {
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
                            (detail, part) = match action {
                                Cancel | Help => (None, 0),
                                Down | PageDown if part + 1 < pages => (detail, part + 1),
                                Up | PageUp if part > 0 => (detail, part - 1),
                                Down | Focus => (Some((page + 1) % startup::SECTION_COUNT), 0),
                                Up | PrevFocus => (
                                    Some(
                                        (page + startup::SECTION_COUNT - 1)
                                            % startup::SECTION_COUNT,
                                    ),
                                    0,
                                ),
                                _ => continue,
                            };
                            dirty = true;
                        } else if let Some(c) = &controls
                            && matches!(action, Up | Down | PageUp | PageDown)
                        {
                            dirty |= c.scroll(
                                &mut interaction,
                                matches!(action, Down | PageDown),
                                matches!(action, PageUp | PageDown),
                            );
                        } else if stage.is_none()
                            && matches!(action, Up | Down | PageUp | PageDown)
                            && prompt.turn(matches!(action, Down | PageDown))
                        {
                            dirty = true;
                        } else if controls.is_some()
                            && action == Pause
                            && matches!(stage, Some(Stage::Consent { .. }))
                        {
                            access.remember = !access.remember;
                            dirty = true;
                        } else if visible
                            && action == Help
                            && matches!(stage, Some(Stage::Consent { .. }))
                        {
                            detail = Some(startup::PRIVACY);
                            dirty = true;
                        } else if let Some(c) = &controls
                            && matches!(stage, Some(Stage::Consent { .. } | Stage::Retry(_)))
                            && matches!(action, Focus | PrevFocus | Open)
                        {
                            if action == Open {
                                match interaction.focus.unwrap_or(Target::Accept) {
                                    Target::Accept => {
                                        self.remember = access.remember;
                                        return Ok(Open);
                                    }
                                    Target::Exit => return Ok(Cancel),
                                    Target::Remember => access.remember = !access.remember,
                                    Target::Details(i) => detail = Some(i),
                                    Target::Terms => detail = Some(startup::PRIVACY),
                                }
                            } else {
                                c.step(&mut interaction, action == PrevFocus);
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
