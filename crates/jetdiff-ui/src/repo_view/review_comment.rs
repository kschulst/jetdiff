//! A comment for the PR is posted from here with `gh`, in the background, and the answer shows as
//! a brief notification. A comment for the embedder goes on with the path on disk.

use gpui::Context;
use jetdiff_app::Notification;
use jetdiff_core::side::Side;
use jetdiff_git::{ReviewComment, ReviewSide};

use super::RepoView;
use crate::file_diff::{CommentTarget, CommentWritten};

impl RepoView {
    /// The PR's number when the repo source is one.
    pub(super) fn pull_request_number(&self) -> Option<u32> {
        let repo = self.repo_source.repos().pull_request()?;
        Some(repo.as_pull_request()?.number)
    }

    pub(super) fn comment_written(&mut self, e: &CommentWritten, cx: &mut Context<Self>) {
        match e.target {
            CommentTarget::Embedder => {
                // On with the path from the repo's root, which only the repo view knows
                let Some(path) = self.repo_source.repos().on_disk(&e.path) else {
                    return;
                };
                cx.emit(CommentWritten {
                    path: path.display().to_string(),
                    ..e.clone()
                });
            }
            CommentTarget::PullRequest => self.post_review_comment(e, cx),
        }
    }

    fn post_review_comment(&mut self, e: &CommentWritten, cx: &mut Context<Self>) {
        let (Some(repo), Some(number)) = (
            self.repo_source.repos().pull_request().cloned(),
            self.pull_request_number(),
        ) else {
            return;
        };
        let comment = ReviewComment {
            path: e.path.clone(),
            side: review_side(e.side),
            line: e.line,
            start: e.start.map(|start| (review_side(start.side), start.line)),
            body: e.text.clone(),
        };
        let slot = self.notification_slot.clone();
        slot.update(cx, |slot, cx| {
            slot.show_brief(Notification::info(format!("Posting on PR #{number} …")), cx)
        });
        cx.spawn(async move |_, cx| {
            let posted = cx
                .background_executor()
                .spawn(async move { repo.post_review_comment(&comment) })
                .await;
            let brief = match posted {
                Ok(_) => Notification::info(format!("Comment posted on PR #{number}")),
                Err(e) => Notification::warning(format!("Not posted on PR #{number}: {e}")),
            };
            slot.update(cx, |slot, cx| slot.show_brief(brief, cx));
        })
        .detach();
    }
}

fn review_side(side: Side) -> ReviewSide {
    match side {
        Side::Left => ReviewSide::Left,
        Side::Right => ReviewSide::Right,
    }
}
