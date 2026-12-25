use super::*;

impl App {
    #[must_use]
    pub fn on_time(&mut self, ms: u64) -> bool {
        if !self.prefix.active() {
            return false;
        }
        let elapsed = ms.saturating_sub(self.prefix.started);
        if elapsed >= 1500 {
            self.prefix = Prefix::default();
            return true;
        }
        if elapsed >= 350 && !self.prefix.hinted {
            self.prefix.hinted = true;
            return true;
        }
        false
    }

    pub fn paste(&mut self, text: &str) {
        self.reset_pointer();
        if let Some(Layer::Help(state)) = &mut self.layer
            && let Some(query) = &mut state.query
        {
            query.push_str(&clean(text));
            *query = clean(query);
            state.offset = 0;
        } else if let Some(Layer::Edit(kind, input, n)) = &mut self.layer {
            let sanitize = if matches!(kind, Editor::Comment(_)) {
                crate::clean_draft
            } else {
                clean
            };
            input.push_str(&sanitize(text));
            *input = sanitize(input);
            *n = 0;
            self.refresh_filter();
        }
    }

    pub(crate) fn editing(&self) -> bool {
        matches!(
            self.layer,
            Some(Layer::Edit(..) | Layer::Help(HelpState { query: Some(_), .. }))
        )
    }

    pub fn input(&mut self, event: KeyEvent, ms: u64) {
        self.reset_pointer();
        let _ = self.on_time(ms);
        self.queue_notice = None;
        self.notice.clear();
        let editing = self.editing();
        if editing
            && let KeyCode::Char(c) = event.code
            && (event.modifiers - KeyModifiers::SHIFT).is_empty()
        {
            self.modal(None, Some(c));
            return;
        }
        let Some(key) = chord(event) else {
            self.prefix = Prefix::default();
            return;
        };
        let keys = &self.config.keys;
        let single = if editing {
            keys.find_editor(&key).or_else(|| {
                if self.filtering_list() || matches!(self.layer, Some(Layer::Help(_))) {
                    return keys.find(&key).filter(|a| matches!(a, PageUp | PageDown));
                }
                // In the playlist filter, printable aliases still belong to the query.
                if matches!(self.layer, Some(Layer::Edit(Editor::Destination, ..))) {
                    keys.find(&key).filter(|a| matches!(a, Focus | PrevFocus))
                } else {
                    None
                }
            })
        } else {
            keys.find(&key)
        };
        if single == Some(Quit) {
            self.prefix = Prefix::default();
            self.action(Quit);
            return;
        }
        if editing {
            if let Some(action) = single {
                if self.filtering_list()
                    && matches!(action, Up | Down | First | Last | PageUp | PageDown)
                {
                    self.move_cursor(action, 1);
                } else {
                    self.modal(Some(action), None);
                }
            }
            return;
        }
        if single == Some(Cancel) && self.prefix.active() {
            self.prefix = Prefix::default();
            return;
        }
        if self.layer.is_none()
            && !self.small()
            && self.prefix.first.is_empty()
            && let Ok(digit) = key.parse::<usize>()
        {
            self.prefix.count = (10 * self.prefix.count + digit).min(999);
            self.prefix.started = ms;
            self.prefix.hinted = false;
            return;
        }
        if self.prefix.first.is_empty() && !keys.continuations(&key).is_empty() {
            self.prefix.first = key;
            self.prefix.hinted = false;
            self.prefix.started = ms;
            return;
        }
        let prefix = std::mem::take(&mut self.prefix);
        let action = if prefix.first.is_empty() {
            single
        } else {
            keys.find(&format!("{} {key}", prefix.first))
        };
        let Some(action) = action else {
            return;
        };
        if action == Erase {
            return;
        }
        if self.small()
            && !matches!(action, Cancel | Quit)
            && !matches!(self.layer, Some(Layer::ConfirmQuit(_)))
        {
            return;
        }
        if self.layer.is_some() {
            self.modal(Some(action), None);
            return;
        }
        if action == Cancel && self.music_loading().is_some() {
            self.set_music_loading(None);
            return;
        }
        let pending = self.pending.take().is_some();
        let retry = self.retry.take();
        if action == Cancel && (pending || retry.is_some()) {
            return;
        }
        if let Some(kind) = retry
            && action == Open
        {
            self.request(kind);
        } else if matches!(action, Up | Down | PageUp | PageDown | First | Last) {
            self.move_cursor(action, prefix.count.max(1));
        } else if prefix.count == 0 {
            self.action(action);
        }
    }
}
