//! The line range for a comment on more than one line. The mouse marks it with a drag or a
//! Shift-click, the keyboard with `V` and the keys that move the cursor. A double click inside it
//! writes a comment on the whole range, and Esc or a click removes it.

use gpui::{Context, MouseButton, MouseDownEvent, MouseMoveEvent};
use jetdiff_viewmodel::{LineRange, PointerTarget};

use super::FileDiffView;

#[derive(Default)]
pub(super) struct LineRangeState {
    /// Where the range was begun. The cursor is the other end.
    anchor: Option<PointerTarget>,
    dragging: bool,
    /// The anchor and cursor before the first click of a double click inside the range, which the
    /// second click gives back.
    before_click: Option<(PointerTarget, PointerTarget)>,
}

impl FileDiffView {
    /// `None` until the range is more than one line.
    pub(super) fn line_range(&self) -> Option<LineRange> {
        let anchor = self.line_range_state.anchor?;
        self.mode.line_range(anchor)
    }

    pub(super) fn is_marking_lines(&self) -> bool {
        self.line_range_state.anchor.is_some()
    }

    pub(super) fn clear_line_range(&mut self) {
        self.line_range_state = LineRangeState::default();
    }

    /// `V`: marks from the cursor's line, or stops marking.
    pub(super) fn toggle_line_range(&mut self, cx: &mut Context<Self>) {
        let anchor = match self.line_range_state.anchor {
            Some(_) => None,
            None => Some(self.mode.cursor_target()),
        };
        self.line_range_state.anchor = anchor;
        cx.notify();
    }

    /// Before the click moves the cursor. Shift keeps the anchor, so the range goes to the click.
    pub(super) fn line_range_mouse_down(&mut self, ev: &MouseDownEvent, target: PointerTarget) {
        let cursor = self.mode.cursor_target();
        let inside = self
            .line_range()
            .is_some_and(|range| range.contains(target));
        let state = &mut self.line_range_state;
        state.dragging = true;
        if ev.modifiers.shift {
            state.anchor.get_or_insert(cursor);
            return;
        }
        if ev.click_count == 1 {
            state.before_click = state
                .anchor
                .filter(|_| inside)
                .map(|anchor| (anchor, cursor));
            state.anchor = Some(target);
        }
    }

    /// The second click of a double click inside the range gives back the range the first click
    /// removed.
    pub(super) fn restore_line_range(&mut self) {
        let Some((anchor, cursor)) = self.line_range_state.before_click.take() else {
            return;
        };
        self.mode.click(cursor);
        self.line_range_state.anchor = Some(anchor);
    }

    /// Moves the cursor to the line under the mouse while the left button is held. `true` if the
    /// range changed.
    pub(super) fn drag_line_range(&mut self, ev: &MouseMoveEvent) -> bool {
        if !self.line_range_state.dragging {
            return false;
        }
        // The button can be let go outside the view, where the mouse up doesn't come
        if ev.pressed_button != Some(MouseButton::Left) {
            self.end_line_range_drag();
            return false;
        }
        let Some(target) = self.hit(ev.position) else {
            return false;
        };
        if target == self.mode.cursor_target() {
            return false;
        }
        self.mode.click(target);
        true
    }

    /// A click without a drag leaves one line, and then nothing is being marked.
    pub(super) fn end_line_range_drag(&mut self) {
        self.line_range_state.dragging = false;
        if self.line_range().is_none() {
            self.line_range_state.anchor = None;
        }
    }
}
