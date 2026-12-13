use super::*;

// Text, prefixes and local editing keys always belong to the editor.
fn editor_key(key: &str) -> bool {
    key.len() > 1 && !key.contains(' ') && !matches!(key, "Space" | "Backspace" | "Home" | "End")
}

impl App {
    pub(crate) fn editor_binding(&self, action: Action) -> &str {
        self.config
            .keys
            .aliases(action)
            .iter()
            .find(|k| editor_key(k))
            .map_or("", String::as_str)
    }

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
        if let Some(Layer::Edit(kind, input, n)) = &mut self.layer {
            let sanitize = if matches!(kind, Editor::Comment(_)) {
                crate::clean_draft
            } else {
                clean
            };
            input.push_str(&sanitize(text));
            *input = sanitize(input);
            *n = 0;
            self.refresh_queue_filter();
        }
    }

    pub fn input(&mut self, event: KeyEvent, ms: u64) {
        self.pointer = mouse::Pointer::default();
        let _ = self.on_time(ms);
        self.notice.clear();
        let editing = matches!(self.layer, Some(Layer::Edit(..)));
        if (!editing
            || !matches!(event.code, KeyCode::Char(_))
            || event
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT))
            && chord(event).is_some_and(|key| self.config.keys.find(&key) == Some(Quit))
        {
            self.prefix = Prefix::default();
            self.action(Quit);
            return;
        }
        if editing {
            // Reserve printable keys, including command prefixes, for text.
            let action = chord(event)
                .filter(|key| editor_key(key))
                .and_then(|key| self.config.keys.find(&key))
                .filter(|action| matches!(action, Open | Cancel | Up | Down));
            self.modal(event, action);
            return;
        }
        let Some(key) = chord(event) else {
            self.prefix = Prefix::default();
            return;
        };
        if key == "Esc" && self.prefix.active() {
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
        let keys = &self.config.keys;
        if self.prefix.first.is_empty() && !keys.continuations(&key).is_empty() {
            self.prefix.first = key;
            self.prefix.hinted = false;
            self.prefix.started = ms;
            return;
        }
        let prefix = std::mem::take(&mut self.prefix);
        let seq = if prefix.first.is_empty() {
            key
        } else {
            format!("{} {key}", prefix.first)
        };
        let Some(action) = keys.find(&seq) else {
            return;
        };
        if self.small()
            && !matches!(action, Cancel | Quit)
            && !matches!(self.layer, Some(Layer::ConfirmQuit(_)))
        {
            return;
        }
        if self.layer.is_some() {
            self.modal(event, Some(action));
            return;
        }
        if matches!(action, Cancel | Back) && self.music_loading().is_some() {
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
