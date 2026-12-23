//! Where a comment goes: to whoever embeds the view, or onto the pull request on GitHub. The
//! choice is kept for the next comment. Tab or a click switches it in the comment being written,
//! and Cmd-Enter and Alt-Enter send one comment to the PR or to the embedder without switching.

use gpui::{App, Context, Div};

use super::FileDiffView;
use crate::button_group::{self, Button};
use crate::theme::UiPalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommentTarget {
    /// The app that embeds the view, which nerdr gives to Claude.
    #[default]
    Embedder,
    PullRequest,
}

impl FileDiffView {
    /// The number of the PR the diff is, so comments can go onto it.
    pub fn set_pull_request(&mut self, number: Option<u32>) {
        self.pull_request = number;
        if number.is_none() {
            self.comment_target = CommentTarget::Embedder;
        }
    }

    /// What a comment goes to when it is sent with Enter.
    pub(super) fn comment_target(&self) -> CommentTarget {
        match self.pull_request {
            Some(_) => self.comment_target,
            None => CommentTarget::Embedder,
        }
    }

    pub(super) fn set_comment_target(&mut self, target: CommentTarget, cx: &mut Context<Self>) {
        if self.pull_request.is_some() {
            self.comment_target = target;
            cx.notify();
        }
    }

    pub(super) fn switch_comment_target(&mut self, cx: &mut Context<Self>) {
        let other = match self.comment_target() {
            CommentTarget::Embedder => CommentTarget::PullRequest,
            CommentTarget::PullRequest => CommentTarget::Embedder,
        };
        self.set_comment_target(other, cx);
    }

    /// `None` when the diff isn't a PR, and there is nothing to choose.
    pub(super) fn comment_target_switch(
        &self,
        palette: &UiPalette,
        scale: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let number = self.pull_request?;
        let view = cx.entity().downgrade();
        Some(target_switch(
            number,
            self.comment_target(),
            move |choice, cx| {
                let _ = view.update(cx, |view, cx| view.set_comment_target(choice, cx));
            },
            palette,
            scale,
        ))
    }
}

/// Claude or the PR, with the one that is chosen filled. The walkthrough has the same.
pub(crate) fn target_switch(
    number: u32,
    target: CommentTarget,
    choose: impl Fn(CommentTarget, &mut App) + Clone + 'static,
    palette: &UiPalette,
    scale: f32,
) -> Div {
    let button = |label: String, choice: CommentTarget| {
        let choose = choose.clone();
        Button::new(label, move |_, _, cx| choose(choice, cx)).active(target == choice)
    };
    let buttons = vec![
        button("Claude".to_owned(), CommentTarget::Embedder),
        button(format!("PR #{number}"), CommentTarget::PullRequest),
    ];
    button_group::group("comment_target", buttons, palette, scale)
}
