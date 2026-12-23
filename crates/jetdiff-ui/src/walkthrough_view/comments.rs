//! Comments on the excerpt at the cursor: `c` writes one, and Enter sends it as in the diff, to
//! whoever embeds the view or onto the PR. It is on the changed lines of the excerpt's hunks in the
//! new version, or in the old one when the excerpt only deletes lines.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, Div, EntityInputHandler, Keystroke, Pixels, Point,
    UTF16Selection, Window, div, prelude::*, px,
};
use jetdiff_core::side::Side;

use super::{Item, WalkthroughView};
use crate::file_diff::{CommentStart, CommentTarget, CommentWritten, target_switch};
use crate::theme::UiPalette;

const BOX_MARGIN: f32 = 16.;
const BOX_PADDING: f32 = 10.;
const BOX_RADIUS: f32 = 6.;
const HEADING_SIZE: f32 = 11.;
const HEADING_GAP: f32 = 8.;

pub(super) struct Draft {
    /// The excerpt among the page's items.
    item: usize,
    text: String,
    /// What a dead key or an input method is composing, before it becomes text.
    marked: Option<String>,
}

/// The lines a comment on an excerpt is on, 1-based.
struct CommentLines {
    path: String,
    side: Side,
    start: usize,
    end: usize,
    code: String,
}

impl WalkthroughView {
    /// The number of the PR the walkthrough is of, so comments can go onto it.
    pub fn set_pull_request(&mut self, number: Option<u32>) {
        self.pull_request = number;
    }

    pub fn is_writing_comment(&self) -> bool {
        self.draft.is_some()
    }

    fn comment_target(&self) -> CommentTarget {
        match self.pull_request {
            Some(_) => self.comment_target,
            None => CommentTarget::Embedder,
        }
    }

    fn set_comment_target(&mut self, target: CommentTarget, cx: &mut Context<Self>) {
        if self.pull_request.is_some() {
            self.comment_target = target;
            cx.notify();
        }
    }

    /// On the excerpt at the cursor. Nothing on a heading or a file.
    pub(super) fn start_comment(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.cursor else {
            return;
        };
        if self.comment_lines(item).is_none() {
            return;
        }
        self.draft = Some(Draft {
            item,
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
            "tab" => {
                let other = match self.comment_target() {
                    CommentTarget::Embedder => CommentTarget::PullRequest,
                    CommentTarget::PullRequest => CommentTarget::Embedder,
                };
                self.set_comment_target(other, cx);
            }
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
        let Some(lines) = self.comment_lines(draft.item).filter(|_| !text.is_empty()) else {
            return;
        };
        let start = (lines.start != lines.end).then_some(CommentStart {
            side: lines.side,
            line: lines.start,
        });
        cx.emit(CommentWritten {
            path: lines.path,
            side: lines.side,
            line: lines.end,
            start,
            code: lines.code,
            text,
            target,
        });
    }

    fn comment_lines(&self, item: usize) -> Option<CommentLines> {
        let Item::Excerpt { file, hunks, .. } = self.items.get(item)? else {
            return None;
        };
        let diff = &self.diffs.get(*file)?.as_ref()?.diff;
        let span = |side: Side| {
            let ranges = hunks
                .iter()
                .map(|&hunk| diff.hunks()[hunk].lines(side))
                .filter(|lines| !lines.is_empty());
            ranges.reduce(|a, b| a.start.min(b.start)..a.end.max(b.end))
        };
        let (side, lines) = match span(Side::Right) {
            Some(lines) => (Side::Right, lines),
            None => (Side::Left, span(Side::Left)?),
        };
        let code: Vec<&str> = lines
            .clone()
            .map(|line| diff.line(side, line).trim_end())
            .collect();
        Some(CommentLines {
            path: self.digest.as_ref()?.files()[*file].file.path.clone(),
            side,
            start: lines.start + 1,
            end: lines.end,
            code: code.join("\n"),
        })
    }

    /// At the bottom of the walkthrough, while a comment is written.
    pub(super) fn comment_box(&self, palette: &UiPalette, cx: &Context<Self>) -> Option<Div> {
        let draft = self.draft.as_ref()?;
        let lines = self.comment_lines(draft.item)?;
        let s = |v: f32| px(v * self.scale);
        let switch = self.pull_request.map(|number| {
            let view = cx.entity().downgrade();
            target_switch(
                number,
                self.comment_target(),
                move |choice, cx| {
                    let _ = view.update(cx, |view, cx| view.set_comment_target(choice, cx));
                },
                palette,
                self.scale,
            )
        });
        let switch_keys = if self.pull_request.is_some() {
            " · Tab switches"
        } else {
            ""
        };
        let on = if lines.start == lines.end {
            format!("{}:{}", lines.path, lines.end)
        } else {
            format!("{}:{}–{}", lines.path, lines.start, lines.end)
        };
        let heading =
            format!("Comment on {on}{switch_keys} · Enter sends · ⇧Enter new line · Esc cancels");
        let text = format!("{}{}▏", draft.text, draft.marked.as_deref().unwrap_or(""));
        Some(
            div()
                .absolute()
                .bottom(s(BOX_MARGIN))
                .left(s(BOX_MARGIN))
                .right(s(BOX_MARGIN))
                .p(s(BOX_PADDING))
                .flex()
                .flex_col()
                .gap(s(HEADING_GAP / 2.))
                .rounded(s(BOX_RADIUS))
                .bg(palette.selected)
                .border_1()
                .border_color(palette.accent)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(HEADING_GAP))
                        .children(switch)
                        .child(
                            div()
                                .text_size(s(HEADING_SIZE))
                                .text_color(palette.muted)
                                .child(heading),
                        ),
                )
                .child(div().text_color(palette.primary).child(text)),
        )
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Typed text, dead keys and input methods, while a comment is written. The text is only added
/// to at the end, so ranges are empty except for what is being composed.
impl EntityInputHandler for WalkthroughView {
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
