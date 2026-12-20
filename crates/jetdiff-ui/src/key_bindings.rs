//! The keys outside the diff as GPUI key bindings, under jetdiff's key context, so they only apply
//! when the focus is inside `RepoView` or `FilePairView`.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};
use jetdiff_app::{AppCommand, BINDINGS};

use crate::file_diff::{ResetZoom, ToggleDiffMode, ZoomIn, ZoomOut};
use crate::help::{HideHelp, ToggleHelp};
use crate::repo_view::{
    FocusDown, FocusLeft, FocusRight, FocusUp, JumpToSource, NextCommit, NextFile, PrevCommit,
    PrevFile, SourceReload, ToggleFileList, ToggleSidePanel, ToggleWalkthrough,
};

pub const KEY_CONTEXT: &str = "jetdiff";

// The views don't handle Quit. Whoever shows them decides what it does, like quitting the app.
actions!(jetdiff, [Quit]);

/// The rest of the keys go through the vim parser in `FileDiffView`.
pub fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let context =
        Rc::new(KeyBindingContextPredicate::parse(KEY_CONTEXT).expect("valid key context"));
    BINDINGS
        .iter()
        .map(|&(keys, command)| {
            // `load` resolves `secondary` to Cmd or Ctrl, which `KeyBinding::new` doesn't
            KeyBinding::load(
                keys,
                action(command),
                Some(context.clone()),
                false,
                None,
                cx,
            )
            .unwrap_or_else(|e| panic!("invalid key binding {keys:?}: {e}"))
        })
        .collect()
}

fn action(command: AppCommand) -> Box<dyn Action> {
    match command {
        AppCommand::ZoomIn => Box::new(ZoomIn),
        AppCommand::ZoomOut => Box::new(ZoomOut),
        AppCommand::ResetZoom => Box::new(ResetZoom),
        AppCommand::FocusLeft => Box::new(FocusLeft),
        AppCommand::FocusDown => Box::new(FocusDown),
        AppCommand::FocusUp => Box::new(FocusUp),
        AppCommand::FocusRight => Box::new(FocusRight),
        AppCommand::ToggleSidePanel => Box::new(ToggleSidePanel),
        AppCommand::ToggleDiffMode => Box::new(ToggleDiffMode),
        AppCommand::NextFile => Box::new(NextFile),
        AppCommand::PrevFile => Box::new(PrevFile),
        AppCommand::NextCommit => Box::new(NextCommit),
        AppCommand::ToggleWalkthrough => Box::new(ToggleWalkthrough),
        AppCommand::PrevCommit => Box::new(PrevCommit),
        AppCommand::SourceReload => Box::new(SourceReload),
        AppCommand::ToggleHelp => Box::new(ToggleHelp),
        AppCommand::HideHelp => Box::new(HideHelp),
        AppCommand::JumpToSource => Box::new(JumpToSource),
        AppCommand::ToggleFileList => Box::new(ToggleFileList),
        AppCommand::Quit => Box::new(Quit),
    }
}
