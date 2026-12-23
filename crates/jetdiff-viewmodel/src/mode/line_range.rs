//! The line range from an anchor to the cursor, for a comment on more than one line.

use std::ops::RangeInclusive;

use jetdiff_core::side::Side;

use super::{DiffMode, ModeState, PointerTarget};
use crate::cursor::Cursor;

/// Lines on one side in Split, rows in Unified and Aligned Split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRange {
    Lines(Side, RangeInclusive<usize>),
    Rows(RangeInclusive<usize>),
}

impl LineRange {
    /// The lines on `side` in Split, or `None` if the range is on the other side or in rows.
    pub fn lines_on(&self, side: Side) -> Option<RangeInclusive<usize>> {
        match self {
            Self::Lines(range_side, lines) if *range_side == side => Some(lines.clone()),
            _ => None,
        }
    }

    /// The rows in Unified and Aligned Split.
    pub fn rows(&self) -> Option<RangeInclusive<usize>> {
        match self {
            Self::Rows(rows) => Some(rows.clone()),
            Self::Lines(..) => None,
        }
    }

    /// A click on `target` lands inside the range.
    pub fn contains(&self, target: PointerTarget) -> bool {
        match (self, target) {
            (Self::Lines(side, lines), PointerTarget::Line(target_side, line)) => {
                *side == target_side && lines.contains(&line)
            }
            (Self::Rows(rows), PointerTarget::Row(row)) => rows.contains(&row),
            _ => false,
        }
    }

    fn span(&self) -> &RangeInclusive<usize> {
        match self {
            Self::Lines(_, lines) => lines,
            Self::Rows(rows) => rows,
        }
    }
}

impl DiffMode {
    /// The cursor as the pointer target a click on its line gives.
    pub fn cursor_target(&self) -> PointerTarget {
        match &self.state {
            ModeState::Split(state) => PointerTarget::Line(state.cursor.side, state.cursor.line),
            ModeState::Rows(state) => PointerTarget::Row(state.row),
        }
    }

    /// From `anchor` to the cursor. `None` when it is one line, and for an anchor from the other
    /// diff mode.
    pub fn line_range(&self, anchor: PointerTarget) -> Option<LineRange> {
        let range = match (anchor, &self.state) {
            (PointerTarget::Line(side, line), ModeState::Split(state)) => {
                // A cursor on the other side counts where it is mirrored to on the anchor's side
                let cursor = if state.cursor.side == side {
                    state.cursor
                } else {
                    state.mirrored_cursor()
                };
                LineRange::Lines(side, ordered(line, cursor.line))
            }
            (PointerTarget::Row(row), ModeState::Rows(state)) => {
                LineRange::Rows(ordered(row, state.row))
            }
            _ => return None,
        };
        let span = range.span();
        (span.end() > span.start()).then_some(range)
    }

    /// The first and the last line of the range in the file.
    pub fn line_range_ends(&self, range: &LineRange) -> (Cursor, Cursor) {
        match (range, &self.state) {
            (LineRange::Lines(side, lines), _) => (
                Cursor::new(*side, *lines.start()),
                Cursor::new(*side, *lines.end()),
            ),
            (LineRange::Rows(rows), ModeState::Rows(state)) => {
                let row_cursor = |index| {
                    let row = state.diff.row(index);
                    Cursor::new(row.side(), row.line())
                };
                (row_cursor(*rows.start()), row_cursor(*rows.end()))
            }
            (LineRange::Rows(_), ModeState::Split(state)) => (state.cursor, state.cursor),
        }
    }

    /// The text of the lines in the range, one per line, without trailing whitespace.
    pub fn line_range_code(&self, range: &LineRange) -> String {
        let lines: Vec<&str> = match (range, &self.state) {
            (LineRange::Lines(side, lines), _) => lines
                .clone()
                .map(|line| self.diff().line(*side, line))
                .collect(),
            (LineRange::Rows(rows), ModeState::Rows(state)) => {
                rows.clone().map(|row| state.diff.text(row)).collect()
            }
            (LineRange::Rows(_), ModeState::Split(_)) => Vec::new(),
        };
        lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn ordered(a: usize, b: usize) -> RangeInclusive<usize> {
    a.min(b)..=a.max(b)
}
