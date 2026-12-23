//! The code in the diff, in Split or Unified: drawing, what the mouse hits and the text width.
//! `FileDiffView` makes a `Painter` in `render` and draws it in the canvas.

mod code_paint;
mod divider;
mod excerpt;
mod fold_waves;
mod split;
mod split_side;
mod unified;
mod visible;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{App, Bounds, Pixels, Point, Window};
use jetdiff_core::side::Side;
use jetdiff_viewmodel::{
    DiffMode, HunkMinimapMark, LineRange, ModeState, PointerTarget, ScrollState, SplitShare,
    Viewport,
};

use self::code_paint::HunkMinimapRects;
pub use self::excerpt::Excerpt;
use self::split::SplitPainter;
use self::split_side::{CursorRow, SideCache};
use self::unified::{RowCache, UnifiedPainter};
use crate::text::TextStyle;
use crate::theme::UiTheme;

/// Lines outside the viewport that are kept shaped, per side.
const CACHE_CAPACITY: usize = 2000;

const SIDES: [Side; 2] = [Side::Left, Side::Right];

/// What paint shares with the events: last bounds, shaped lines and the hunk minimap.
pub struct Shared {
    pub bounds: Cell<Option<Bounds<Pixels>>>,
    /// The widest line that has been drawn, for max horizontal scroll.
    pub widest: Cell<f32>,
    split_lines: RefCell<[SideCache; 2]>,
    split_hunk_minimaps: RefCell<[HunkMinimapRects; 2]>,
    unified_rows: RefCell<RowCache>,
    unified_hunk_minimap: RefCell<HunkMinimapRects>,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            bounds: Cell::new(None),
            widest: Cell::new(0.),
            split_lines: RefCell::new(new_side_caches()),
            split_hunk_minimaps: RefCell::default(),
            unified_rows: RefCell::new(RowCache::new(CACHE_CAPACITY)),
            unified_hunk_minimap: RefCell::default(),
        }
    }

    /// A new file or new content.
    pub fn clear(&self) {
        *self.split_lines.borrow_mut() = new_side_caches();
        *self.unified_rows.borrow_mut() = RowCache::new(CACHE_CAPACITY);
        self.widest.set(0.);
    }

    /// The key has the font size, so zoom clears the cache.
    pub fn set_style(&self, style: &TextStyle) {
        for cache in self.split_lines.borrow_mut().iter_mut() {
            cache.set_key(style.cache_key());
        }
        self.unified_rows.borrow_mut().set_key(style.cache_key());
        self.widest.set(0.);
    }

    /// The hunk minimap is recomputed the next time it is drawn.
    pub fn clear_hunk_minimaps(&self) {
        *self.split_hunk_minimaps.borrow_mut() = Default::default();
        *self.unified_hunk_minimap.borrow_mut() = Default::default();
    }
}

fn new_side_caches() -> [SideCache; 2] {
    [
        SideCache::new(CACHE_CAPACITY),
        SideCache::new(CACHE_CAPACITY),
    ]
}

/// What decides where things are on screen besides the bounds: the text style and, in Split, the
/// share of the width Left gets.
#[derive(Clone, Copy)]
pub struct CodeLayout<'a> {
    pub style: &'a TextStyle,
    pub split_share: SplitShare,
}

pub fn hit(
    mode: &DiffMode,
    code_layout: CodeLayout,
    bounds: Bounds<Pixels>,
    scroll_y: [f32; 2],
    position: Point<Pixels>,
) -> Option<PointerTarget> {
    match mode.state() {
        ModeState::Split(state) => split::hit(
            &state.diff,
            &state.folding,
            code_layout,
            bounds,
            scroll_y,
            position,
        )
        .map(|(side, line)| PointerTarget::Line(side, line)),
        ModeState::Rows(state) => unified::hit(
            &state.diff,
            &state.folding,
            code_layout.style,
            bounds,
            scroll_y[0],
            position,
        )
        .map(PointerTarget::Row),
    }
}

/// Split scrolls the side the mouse is over, and the divider counts as the nearest side.
pub fn wheel(
    mode: &mut DiffMode,
    bounds: Option<Bounds<Pixels>>,
    split_share: SplitShare,
    x: Pixels,
    delta_y: f32,
    viewport: Viewport,
) {
    let side = bounds.map(|bounds| split::side_at(bounds, split_share, x));
    mode.wheel(side, delta_y, viewport);
}

pub fn text_width(mode: &DiffMode, code_layout: CodeLayout, bounds: Bounds<Pixels>) -> f32 {
    match mode.state() {
        ModeState::Split(state) => split::text_width(&state.diff, code_layout, bounds),
        ModeState::Rows(state) => unified::text_width(&state.diff, code_layout.style, bounds),
    }
}

/// What to draw in one frame.
pub enum Painter {
    Split(SplitPainter),
    Unified(UnifiedPainter),
}

impl Painter {
    /// `shown` is the scroll as it is shown now, in the middle of any animation.
    pub fn new(
        mode: &DiffMode,
        hunk_minimap_marks: &Rc<[Vec<HunkMinimapMark>; 2]>,
        code_layout: CodeLayout,
        shown: ScrollState,
        focused: bool,
        scale: f32,
        theme: UiTheme,
    ) -> Self {
        let scroll_x = snap(shown.x, scale);
        let style = code_layout.style.clone();
        match mode.state() {
            ModeState::Split(state) => {
                // The other side shows the mirrored cursor more faintly, so you see where H and L land.
                // IntelliJ paints the cursor row only on the active side.
                let cursor = state.cursor;
                let mirrored = state.mirrored_cursor();
                let cursor_rows = SIDES.map(|side| {
                    let side_cursor = if side == cursor.side {
                        cursor
                    } else {
                        mirrored
                    };
                    CursorRow {
                        line: side_cursor.line,
                        active: focused && side == cursor.side,
                    }
                });
                Self::Split(SplitPainter {
                    diff: state.diff.clone(),
                    folding: state.folding.clone(),
                    theme,
                    style,
                    hunk_minimap_marks: hunk_minimap_marks.clone(),
                    scroll_y: shown.y.map(|y| snap(y, scale)),
                    scroll_x,
                    cursor_rows,
                    line_ranges: [None, None],
                    split_share: code_layout.split_share,
                })
            }
            ModeState::Rows(state) => Self::Unified(UnifiedPainter {
                diff: state.diff.clone(),
                folding: state.folding.clone(),
                theme,
                style,
                scroll_y: snap(shown.y[0], scale),
                scroll_x,
                cursor_row: Some(CursorRow {
                    line: state.row,
                    active: focused,
                }),
                line_range: None,
                hunk_minimap: true,
            }),
        }
    }

    /// The lines marked for a comment.
    pub fn with_line_range(mut self, line_range: Option<&LineRange>) -> Self {
        match &mut self {
            Self::Split(painter) => {
                painter.line_ranges =
                    SIDES.map(|side| line_range.and_then(|range| range.lines_on(side)));
            }
            Self::Unified(painter) => painter.line_range = line_range.and_then(LineRange::rows),
        }
        self
    }

    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        shared: &Shared,
        window: &mut Window,
        cx: &mut App,
    ) {
        // The handle over the diff divider is placed from the bounds, so a new width needs a new frame too
        let previous = shared.bounds.replace(Some(bounds));
        if previous != Some(bounds) {
            window.refresh();
        }
        let widest = match self {
            Self::Split(painter) => painter.paint(
                bounds,
                &mut shared.split_lines.borrow_mut(),
                &mut shared.split_hunk_minimaps.borrow_mut(),
                window,
                cx,
            ),
            Self::Unified(painter) => painter.paint(
                bounds,
                &mut shared.unified_rows.borrow_mut(),
                &mut shared.unified_hunk_minimap.borrow_mut(),
                window,
                cx,
            ),
        };
        shared.widest.set(shared.widest.get().max(widest));
    }
}

/// Snaps to whole device pixels so edges and text don't get blurry in the middle of a scroll.
fn snap(y: f32, scale: f32) -> f32 {
    (y * scale).round() / scale
}
