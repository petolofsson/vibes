//! Display-only sidebar data. Provider identifiers remain in the signed-in host.
use super::*;
use std::borrow::Cow;
use unicode_width::UnicodeWidthStr;

pub(crate) const INFO_WIDTH: u16 = "Lyrics | Comments | Related | Queue".len() as u16 + 4;

impl App {
    // Share tab order and availability between the mouse and keyboard.
    pub(crate) fn info_tabs(&self) -> impl Iterator<Item = (Action, Pane)> + Clone {
        [
            (Lyrics, Pane::Lyrics),
            (Comments, Pane::Comments),
            (Related, Pane::Related),
            (Queue, Pane::Queue),
        ]
        .into_iter()
        .filter(|&(action, _)| self.supported(action))
    }

    pub(super) fn adjacent_info_tab(&self, next: bool) -> Option<Action> {
        let mut tabs = self.info_tabs();
        let index = tabs.clone().position(|(_, pane)| pane == self.context)?;
        let count = tabs.clone().count();
        let step = if next { 1 } else { count - 1 };
        tabs.nth((index + step) % count).map(|(action, _)| action)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    pub author: String,
    pub text: String,
    pub replies: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Conversation {
    pub open: bool,
    pub offset: usize,
    pub(super) anchor: Option<usize>,
    size: (u16, u16),
    pub replies: Vec<Comment>,
    pub rows: Vec<(bool, String)>,
    pub status: &'static str,
}

#[derive(Debug)]
pub(crate) struct Draft {
    pub channel: String,
    pub parent: Option<usize>,
}

// Borrow complete words where possible. Even an unbroken URL or a CJK line
// can be wrapped without splitting a terminal grapheme.
pub(crate) fn wrap(text: &str, width: u16) -> Vec<&str> {
    let mut result = Vec::new();
    let width = usize::from(width.max(1));
    for raw in text.split('\n') {
        let mut rest = raw.trim();
        loop {
            let mut cells = 0;
            let mut space = None;
            let mut end = rest.len();
            for (i, glyph) in rest.grapheme_indices(true) {
                if glyph.trim().is_empty() {
                    space = Some(i);
                }
                cells += glyph.width();
                if cells > width && i > 0 {
                    end = space.unwrap_or(i);
                    break;
                }
            }
            result.push(rest[..end].trim_end());
            rest = rest[end..].trim_start();
            if rest.is_empty() {
                break;
            }
        }
    }
    result
}

#[test]
fn wrap_keeps_graphemes_and_does_not_add_blank_rows_at_exact_width() {
    assert_eq!(
        wrap("word example  tail", 4),
        ["word", "exam", "ple", "tail"]
    );
    assert_eq!(
        wrap("海海e\u{301}🦀\n\nabc", 4),
        ["海海", "e\u{301}🦀", "", "abc"]
    );
}

impl App {
    pub(crate) fn artist_name(&self, id: u16) -> Cow<'_, str> {
        if self.music.is_some() {
            let name = self.track_channel(id).unwrap_or_default();
            name.strip_suffix(" - Topic").unwrap_or(name).into()
        } else if self.is_local() {
            "".into()
        } else {
            Item::Track(id).subtitle()
        }
    }

    pub(crate) fn same_artist(&self, item: Item) -> bool {
        let Item::Track(id) = item else { return false };
        let artist = self.artist_name(self.side_id());
        !artist.is_empty() && artist.eq_ignore_ascii_case(&self.artist_name(id))
    }

    pub(super) fn group_related(&mut self, items: &[Item]) {
        self.invalidate_targets();
        let mut rows = items.to_vec();
        rows.retain(|i| *i != Item::Track(self.side_id()));
        rows.sort_by_key(|&i| !self.same_artist(i));
        self.related = Some(rows.into());
        self.side_cursor = 0;
    }

    pub(crate) fn queued_related(&self) -> Option<usize> {
        let &Item::Track(id) = self.related().get(self.side_cursor)? else {
            return None;
        };
        self.player.queue().iter().position(|e| e.track.get() == id)
    }

    pub(super) fn enqueue_related(&mut self) {
        if let Some(at) = self.queued_related() {
            self.action(Queue);
            self.queue_cursor = at;
        } else if let Some(&Item::Track(id)) = self.related().get(self.side_cursor) {
            if self.player.append(&[id]) {
                self.queue_feedback(false, 1);
            } else {
                self.notice = "Queue limit reached".into();
            }
        }
    }

    pub fn thread_target(&self) -> Option<(u16, usize)> {
        self.conversation
            .open
            .then_some((self.comments_target()?, self.side_cursor))
    }

    pub fn display_replies(
        &mut self,
        target: (u16, usize),
        replies: Vec<Comment>,
        status: &'static str,
    ) {
        if self.thread_target() == Some(target) {
            self.invalidate_targets();
            self.conversation.size = (0, 0);
            self.conversation.replies = replies;
            self.conversation.status = status;
            self.reflow_thread();
        }
    }

    pub(super) fn open_thread(&mut self) {
        if let Some(note) = self.remote_notes().get(self.side_cursor) {
            self.conversation = Conversation {
                open: true,
                status: if note.replies > 0 {
                    "Loading replies..."
                } else {
                    "Be the first to reply"
                },
                ..Default::default()
            };
            self.reflow_thread();
        }
    }

    pub(super) fn reflow_thread(&mut self) {
        if !self.conversation.open || self.small() || self.titles_only() {
            return;
        }
        let body = self.info_body(Pane::Comments);
        let width = body.width;
        let size = (width, body.height);
        if self.conversation.size == size {
            return;
        }
        self.conversation.size = size;
        // Count non-space bytes so new line breaks and trimmed spaces do not
        // change the passage. Keep the anchor through temporary end clamping.
        let length = |(_, text): &(bool, String)| {
            text.chars()
                .filter(|c| !c.is_whitespace())
                .map(char::len_utf8)
                .sum::<usize>()
        };
        let thread = &mut self.conversation;
        let anchor = *thread
            .anchor
            .get_or_insert_with(|| thread.rows.iter().take(thread.offset).map(length).sum());
        let mut rows = Vec::new();
        if let Some(parent) = self.remote_notes().get(self.side_cursor) {
            for msg in std::iter::once(parent).chain(&self.conversation.replies) {
                if !rows.is_empty() {
                    rows.push((false, String::new()));
                }
                rows.push((true, msg.author.clone()));
                rows.extend(
                    wrap(&msg.text, width)
                        .into_iter()
                        .map(|line| (false, line.to_owned())),
                );
            }
        }
        if !self.conversation.status.is_empty() && (body.height > 2 || rows.is_empty()) {
            rows.push((true, self.conversation.status.into()));
        }
        let mut bytes = 0;
        let offset = rows
            .iter()
            .position(|row| {
                bytes += length(row);
                bytes > anchor
            })
            .unwrap_or(rows.len());
        self.conversation.rows = rows;
        self.conversation.offset = offset.min(self.thread_limit());
    }

    pub(crate) fn thread_limit(&self) -> usize {
        self.conversation
            .rows
            .len()
            .saturating_sub(self.info_body(Pane::Comments).height.saturating_sub(1) as usize)
    }

    pub(super) fn compose(&mut self, reply: bool) {
        let track = self.side_id();
        if track == 0 {
            return;
        }
        if self.focus != Pane::Comments {
            self.action(Comments);
        }
        if self.public_comments() {
            if self.comments_target() != Some(track) {
                return;
            }
            let parent = reply.then_some(self.side_cursor);
            self.music_request(MusicRequest::Compose { track, parent });
        } else {
            self.layer = Some(Layer::Edit(Editor::Comment(track), String::new(), 0));
        }
    }

    pub fn start_public_draft(&mut self, track: u16, parent: Option<usize>, channel: String) {
        if self.comments_target() == Some(track)
            && parent.is_none_or(|i| self.remote_notes().get(i).is_some())
        {
            self.draft = Some(Draft { channel, parent });
            self.layer = Some(Layer::Edit(Editor::Comment(track), String::new(), 0));
        }
    }
}
