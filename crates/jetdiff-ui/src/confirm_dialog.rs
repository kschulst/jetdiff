//! Asks before something is done, like a rollback. Whoever shows it handles Enter and Esc.

use gpui::{Div, SharedString, div, prelude::*, px, relative};

use crate::help::key_label;
use crate::text::SANS;
use crate::theme::UiPalette;

/// Long questions wrap. The width is fixed, since GPUI measures text without one as a single line,
/// and the wrapped lines would run out of the box.
const WIDTH: f32 = 420.;
/// How far down the window the dialog starts.
const TOP_FRACTION: f32 = 0.2;
const GAP: f32 = 6.;
const HORIZONTAL_PADDING: f32 = 16.;
const VERTICAL_PADDING: f32 = 12.;
const RADIUS: f32 = 6.;
const TEXT_SIZE: f32 = 13.;
const LABEL_GAP: f32 = 4.;

pub fn confirm_dialog(question: impl Into<SharedString>, palette: &UiPalette, scale: f32) -> Div {
    confirm_dialog_with(question, None, palette, scale)
}

/// With `choice` between the question and the keys, like buttons for what to answer yes with.
pub fn confirm_dialog_with(
    question: impl Into<SharedString>,
    choice: Option<Div>,
    palette: &UiPalette,
    scale: f32,
) -> Div {
    let scaled = |size: f32| px(size * scale);
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(relative(TOP_FRACTION))
        .child(
            div()
                .w(scaled(WIDTH))
                .flex()
                .flex_col()
                .gap(scaled(GAP))
                .px(scaled(HORIZONTAL_PADDING))
                .py(scaled(VERTICAL_PADDING))
                .bg(palette.surface)
                .border_1()
                .border_color(palette.border)
                .rounded(scaled(RADIUS))
                .shadow_lg()
                .font_family(SANS)
                .text_size(scaled(TEXT_SIZE))
                .text_color(palette.primary)
                .child(question.into())
                .children(choice)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scaled(LABEL_GAP))
                        .text_color(palette.muted)
                        .child(key_label("Enter", palette, scale))
                        .child("yes")
                        .child(
                            div()
                                .ml(scaled(LABEL_GAP))
                                .child(key_label("Esc", palette, scale)),
                        )
                        .child("no"),
                ),
        )
}
