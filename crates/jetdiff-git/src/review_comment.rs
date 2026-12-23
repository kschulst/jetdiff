//! A comment on lines in a PR, posted with `gh api` as a review comment on the head that is shown.

use crate::{PullRequest, Repo, gh};

/// The side of the diff on GitHub: Left is the base, Right the PR's head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewSide {
    Left,
    Right,
}

impl ReviewSide {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
        }
    }
}

/// `path` is from the repo's root and the lines are 1-based. `start` is the first line when the
/// comment is on more than one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    pub path: String,
    pub side: ReviewSide,
    pub line: usize,
    pub start: Option<(ReviewSide, usize)>,
    pub body: String,
}

impl Repo {
    /// `None` when the repo source isn't a PR.
    pub fn as_pull_request(&self) -> Option<&PullRequest> {
        self.pull_request.as_ref()
    }

    /// Posts at once, not as part of a review. Returns the link to the comment.
    pub fn post_review_comment(&self, comment: &ReviewComment) -> Result<String, String> {
        let pr = self
            .pull_request
            .as_ref()
            .ok_or_else(|| "the diff isn't a pull request".to_owned())?;
        let head = self
            .right_side
            .as_deref()
            .ok_or_else(|| "the pull request has no head".to_owned())?;
        let endpoint = format!("repos/{}/pulls/{}/comments", pr.slug, pr.number);
        let fields = fields(comment, head);
        let mut args = vec!["api", "--method", "POST", &endpoint];
        for field in &fields {
            args.extend([field.flag, &field.value]);
        }
        args.extend(["--jq", ".html_url"]);
        gh(&self.root, &args).map(|link| link.trim_end().to_owned())
    }
}

struct Field {
    /// `-f` is sent as text, `-F` as a number. Only `-F` reads a file for a value starting with `@`.
    flag: &'static str,
    value: String,
}

fn fields(comment: &ReviewComment, head: &str) -> Vec<Field> {
    let text = |name: &str, value: &str| Field {
        flag: "-f",
        value: format!("{name}={value}"),
    };
    let number = |name: &str, value: usize| Field {
        flag: "-F",
        value: format!("{name}={value}"),
    };
    let mut fields = vec![
        text("body", &comment.body),
        text("commit_id", head),
        text("path", &comment.path),
        number("line", comment.line),
        text("side", comment.side.name()),
    ];
    // GitHub wants the start before the line, and nothing for one line
    if let Some((side, line)) = comment.start
        && (side, line) != (comment.side, comment.line)
    {
        fields.push(number("start_line", line));
        fields.push(text("start_side", side.name()));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(start: Option<(ReviewSide, usize)>) -> ReviewComment {
        ReviewComment {
            path: "src/a.rs".into(),
            side: ReviewSide::Right,
            line: 14,
            start,
            body: "@why\nnow".into(),
        }
    }

    fn values(fields: &[Field]) -> Vec<(&str, &str)> {
        fields
            .iter()
            .map(|field| (field.flag, field.value.as_str()))
            .collect()
    }

    #[test]
    fn one_line_has_no_start_and_the_text_is_not_read_as_a_file() {
        assert_eq!(
            values(&fields(&comment(None), "abc")),
            [
                ("-f", "body=@why\nnow"),
                ("-f", "commit_id=abc"),
                ("-f", "path=src/a.rs"),
                ("-F", "line=14"),
                ("-f", "side=RIGHT"),
            ]
        );
    }

    #[test]
    fn a_line_range_has_its_start() {
        let fields = fields(&comment(Some((ReviewSide::Left, 12))), "abc");
        assert_eq!(
            values(&fields)[5..],
            [("-F", "start_line=12"), ("-f", "start_side=LEFT")]
        );
    }
}
