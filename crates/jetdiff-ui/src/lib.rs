//! The GPUI layer. Draws only what `jetdiff-viewmodel` computes.

mod button_group;
mod cache;
mod code_viewer;
mod commit_list;
mod confirm_dialog;
mod diff_divider_handle;
mod drag_handle;
mod file_diff;
mod file_pair_view;
mod file_tree;
mod help;
mod icons;
mod key_bindings;
mod keystroke;
mod list;
mod notification_slot_view;
mod repo_view;
mod settings;
mod settings_dialog;
pub use settings_dialog::SettingsHost;
mod side_panel_size;
#[cfg(test)]
mod temp_repo;
#[cfg(test)]
mod test_app;
mod text;
mod theme;
mod walkthrough_view;
mod watcher;

pub use file_diff::{
    CommentStart, CommentTarget, CommentWritten, ResetZoom, ToggleDiffMode, ZoomIn, ZoomOut,
};
pub use file_pair_view::FilePairView;
pub use help::{HideHelp, ToggleHelp};
pub use icons::Assets;
pub use key_bindings::{KEY_CONTEXT, Quit, key_bindings};
pub use repo_view::{
    FocusDown, FocusLeft, FocusRight, FocusUp, JumpToSource, NextCommit, NextFile, OpenSource,
    PrevCommit, PrevFile, RepoView, SourceReload, ToggleFileList, ToggleSidePanel,
    ToggleWalkthrough,
};
pub use settings::Settings;
pub use text::load_font;
pub use theme::UiTheme;

/// Duration of an animated jump, in the diff and the walkthrough.
const NAV_ANIMATION_MS: f32 = 170.;
