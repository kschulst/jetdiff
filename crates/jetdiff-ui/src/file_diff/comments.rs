//! Comments on a line or a line range: `c` or a double click writes one under the cursor's line,
//! and Enter sends it to whoever embeds the view or onto the PR, as `comment_target` says. A
//! comment that is sent shows under its line when the cursor is there.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, Div, EntityInputHandler, Keystroke, Pixels, Point,
    UTF16Selection, Window, div, prelude::*, px,
};
use jetdiff_core::side::Side;
use jetdiff_viewmodel::{Cursor, LineRange, ModeState, Viewport};

use super::FileDiffView;
use super::comment_target::CommentTarget;
use crate::theme::UiTheme;

/// Sent when a comment is written. `line` is 1-based, and `code` is the text on the lines. On a
/// line range, `side` and `line` are its last line and `start` its first. For the PR, `path` is
/// the file in the PR's head, or on Left for a deleted file.
#[derive(Debug, Clone)]
pub struct CommentWritten {
    pub path: String,
    pub side: Side,
    pub line: usize,
    pub start: Option<CommentStart>,
    pub code: String,
    pub text: String,
    pub target: CommentTarget,
}

/// The first line of a comment on a line range, 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentStart {
    pub side: Side,
    pub line: usize,
}

pub(super) struct Draft {
    cursor: Cursor,
    line_range: Option<LineRange>,
    text: String,
    /// What a dead key or an input method is composing, before it becomes text.
    marked: Option<String>,
}

pub(super) struct Sent {
    paths: [String; 2],
    cursor: Cursor,
    text: String,
}

impl FileDiffView {
    pub(crate) fn is_writing_comment(&self) -> bool {
        self.draft.is_some()
    }

    /// The cursor where it is, also on Left in Split, and the top of its line in the document.
    fn cursor_with_top(&self, viewport: Viewport) -> (Cursor, Side, f32) {
        match self.mode.state() {
            ModeState::Split(state) => {
                let cursor = state.cursor;
                let layout = state.folding.layout(cursor.side, viewport.line_height);
                (cursor, cursor.side, layout.line_top(cursor.line))
            }
            ModeState::Rows(state) => {
                let row = state.diff.row(state.row);
                let top = state
                    .folding
                    .layout(viewport.line_height)
                    .line_top(state.row);
                (Cursor::new(row.side(), row.line()), Side::Right, top)
            }
        }
    }

    pub(super) fn start_comment(&mut self, cx: &mut Context<Self>) {
        let Some(viewport) = self.viewport() else {
            return;
        };
        if self.paths.iter().all(String::is_empty) {
            return;
        }
        let (cursor, _, _) = self.cursor_with_top(viewport);
        self.draft = Some(Draft {
            cursor,
            line_range: self.line_range(),
            text: String::new(),
            marked: None,
        });
        cx.notify();
    }

    /// `false` for a key that should go on to whoever is around the view, like Cmd keys.
    pub(super) fn comment_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(draft) = &mut self.draft else {
            return false;
        };
        let platform = k.modifiers.platform;
        // Enter and Backspace belong to the input method while it composes
        if draft.marked.is_some() && !platform {
            return false;
        }
        match k.key.as_str() {
            "escape" => self.draft = None,
            "enter" if k.modifiers.shift => draft.text.push('\n'),
            "enter" if platform && self.pull_request.is_some() => {
                self.send_comment(CommentTarget::PullRequest, cx)
            }
            "enter" if k.modifiers.alt => self.send_comment(CommentTarget::Embedder, cx),
            "enter" => self.send_comment(self.comment_target(), cx),
            "tab" => self.switch_comment_target(cx),
            "backspace" => {
                draft.text.pop();
            }
            "v" if platform => {
                if let Some(text) = cx
                    .read_from_clipboard()
                    .and_then(|c: ClipboardItem| c.text())
                {
                    draft.text.push_str(&text);
                }
            }
            // Text comes through the platform's input, so dead keys like ` and input methods work
            _ if platform || !k.modifiers.control => return false,
            _ => {}
        }
        cx.notify();
        true
    }

    fn send_comment(&mut self, target: CommentTarget, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let text = draft.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let (start, end, code) = match &draft.line_range {
            Some(range) => {
                let (start, end) = self.mode.line_range_ends(range);
                (Some(start), end, self.mode.line_range_code(range))
            }
            None => {
                let code = self.mode.diff().line(draft.cursor.side, draft.cursor.line);
                (None, draft.cursor, code.trim_end().to_owned())
            }
        };
        self.sent.push(Sent {
            paths: self.paths.clone(),
            cursor: draft.cursor,
            text: text.clone(),
        });
        self.clear_line_range();
        let path = match target {
            CommentTarget::Embedder => &self.paths[end.side.select(0, 1)],
            // GitHub has one path per file, the one in the head
            CommentTarget::PullRequest if self.paths[1].is_empty() => &self.paths[0],
            CommentTarget::PullRequest => &self.paths[1],
        };
        cx.emit(CommentWritten {
            path: path.clone(),
            side: end.side,
            line: end.line + 1,
            start: start.map(|start| CommentStart {
                side: start.side,
                line: start.line + 1,
            }),
            code,
            text,
            target,
        });
        // The PR's answer comes later, from whoever posts it
        if target == CommentTarget::Embedder {
            self.show_brief("Comment sent", cx);
        }
    }

    /// What the comment being written is on, for its heading.
    fn draft_lines(&self, draft: &Draft) -> String {
        match &draft.line_range {
            Some(range) => {
                let (start, end) = self.mode.line_range_ends(range);
                format!("Comment on lines {}–{}", start.line + 1, end.line + 1)
            }
            None => "Comment".to_owned(),
        }
    }

    /// Under the cursor's line: the comment being written, or the ones sent on that line.
    pub(super) fn comment_box(
        &self,
        theme: &UiTheme,
        scale: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let viewport = self.viewport()?;
        let (cursor, side, top) = self.cursor_with_top(viewport);
        let switch_keys = if self.pull_request.is_some() {
            " · Tab switches"
        } else {
            ""
        };
        let (heading, text, writing) = match &self.draft {
            Some(draft) => (
                format!(
                    "{}{switch_keys} · Enter sends · ⇧Enter new line · Esc cancels",
                    self.draft_lines(draft)
                ),
                format!("{}{}▏", draft.text, draft.marked.as_deref().unwrap_or("")),
                true,
            ),
            None => {
                let sent: Vec<&str> = self
                    .sent
                    .iter()
                    .filter(|s| s.paths == self.paths && s.cursor == cursor)
                    .map(|s| s.text.as_str())
                    .collect();
                if sent.is_empty() {
                    return None;
                }
                ("Sent".to_owned(), sent.join("\n\n"), false)
            }
        };
        let y = top - self.scroll.shown().y(side) + viewport.line_height;
        if y < 0. || y > self.viewport_height {
            return None;
        }
        let palette = theme.palette;
        let scaled = |size: f32| px(size * scale);
        let switch = writing
            .then(|| self.comment_target_switch(&palette, scale, cx))
            .flatten();
        let heading = div()
            .flex()
            .items_center()
            .gap(scaled(8.))
            .children(switch)
            .child(
                div()
                    .text_size(scaled(11.))
                    .text_color(palette.muted)
                    .child(heading),
            );
        Some(
            div()
                .absolute()
                .top(px(y))
                .left(scaled(48.))
                .right(scaled(24.))
                .px(scaled(10.))
                .py(scaled(6.))
                .flex()
                .flex_col()
                .gap(scaled(4.))
                .rounded(scaled(6.))
                .bg(palette.selected)
                .border_1()
                .border_color(if writing {
                    palette.accent
                } else {
                    palette.border
                })
                .child(heading)
                .child(div().text_color(palette.primary).child(text)),
        )
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Typed text, dead keys and input methods, while a comment is written. The text is only added
/// to at the end, so ranges are empty except for what is being composed.
impl EntityInputHandler for FileDiffView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self
            .draft
            .as_ref()
            .and_then(|d| d.marked.as_deref())
            .map_or(0, utf16_len);
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.draft.as_ref()?.marked.as_deref()?;
        Some(0..utf16_len(marked))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.draft {
            draft.marked = None;
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = &mut self.draft {
            draft.marked = None;
            draft.text.push_str(text);
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(draft) = &mut self.draft {
            draft.marked = (!text.is_empty()).then(|| text.to_owned());
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
