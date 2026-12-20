//! A repo source: its changed files, the file being shown, and reading it again.

mod read;
mod show;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use jetdiff_files::{ChangedFile, Tree};
use jetdiff_git::Repo;

use crate::actions::RollbackRequest;
use crate::commits::{Commits, RepoHistory, Selected};
use crate::content::build_diff;
use crate::files::Files;
use crate::notification::Notification;
use crate::repos::Repos;
use crate::watcher::DiskChange;
use read::{Opened, RepoRoot, Trigger};
pub use read::{ReadJob, RepoRead};
pub use show::{Applied, Show, Shown};

#[derive(Clone, PartialEq)]
struct ShownFile {
    file: ChangedFile,
    content: Result<[String; 2], String>,
    /// Part of what is shown, so switching from Branch to Local changes is not `Show::Unchanged`.
    can_rollback: bool,
}

pub struct RepoSource {
    repos: Repos,
    opened: Opened,
    /// What the commit list has selected. A commit or pull request opened directly has no commit list,
    /// and is only read again on a source reload.
    selected: Selected,
    /// What `changed_files` is from. Becomes equal to `selected` when a read is applied.
    last_read_selected: Selected,
    changed_files: Rc<[ChangedFile]>,
    /// What the diff shows now. The same after a read leaves the position alone.
    shown: Option<ShownFile>,
}

impl RepoSource {
    /// `rev` against its parent, in the repo `dir` is in.
    pub fn commit(dir: &Path, rev: &str) -> Result<Self, String> {
        let repo = Repo::commit(dir, rev)?;
        Self::without_commit_list(repo.clone(), Opened::Commit(repo))
    }

    pub fn pull_request(repo: Repo) -> Result<Self, String> {
        Self::without_commit_list(repo, Opened::PullRequest)
    }

    fn without_commit_list(repo: Repo, opened: Opened) -> Result<Self, String> {
        let repos = Repos::one(repo);
        let changed_files = repos.changed_files()?;
        Ok(Self {
            repos,
            opened,
            selected: Selected::branch(),
            last_read_selected: Selected::branch(),
            changed_files: changed_files.into(),
            shown: None,
        })
    }

    /// The repo or worktree `dir` is in, with the commit list. Starts on Branch, or on Local changes
    /// when the branch has no commits of its own.
    pub fn open(dir: &Path) -> Result<(Self, Commits), String> {
        Ok(Self::from_open_job(Self::open_job(dir).run()?))
    }

    /// `open` in two parts, so an app can run git in the background, since a `RepoSource` can't
    /// be sent there.
    pub fn open_job(dir: &Path) -> ReadJob {
        Self::branch_job(vec![RepoRoot {
            name: None,
            folder: dir.to_owned(),
        }])
    }

    pub fn from_open_job(read: RepoRead) -> (Self, Commits) {
        let (source, histories) = Self::from_branch_read(read);
        let commits = match histories.into_iter().next() {
            Some(history) => Commits::new(history.branch_name, history.history),
            None => Commits::new(None, Default::default()),
        };
        (source, commits)
    }

    /// Branch in each of `repos`, the repos in the workspace `dir`, in one file tree. Starts on the
    /// workspace, with the repos under it in the commit list.
    pub fn open_workspace(dir: &Path, repos: Vec<PathBuf>) -> Result<(Self, Commits), String> {
        let roots = repos
            .into_iter()
            // The name in the workspace, not where a symlink leads, so two repos never share one
            .map(|folder| RepoRoot {
                name: Some(
                    folder
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
                folder,
            })
            .collect();
        let (source, histories) = Self::from_branch_read(Self::branch_job(roots).run()?);
        Ok((source, Commits::workspace(folder_name(dir), histories)))
    }

    fn branch_job(roots: Vec<RepoRoot>) -> ReadJob {
        ReadJob {
            opened: Opened::Branch(roots),
            selected: Selected::branch(),
            trigger: Trigger::SelectionChanged,
        }
    }

    fn from_branch_read(read: RepoRead) -> (Self, Vec<RepoHistory>) {
        let RepoRead {
            selected,
            repos,
            changed_files,
            histories,
            ..
        } = read;
        // Later reads start from each repo's root, which stays when a subfolder it was opened in goes
        let roots = repos
            .each()
            .map(|(name, repo)| RepoRoot {
                name: name.map(str::to_owned),
                folder: repo.root().to_owned(),
            })
            .collect();
        let source = Self {
            repos,
            opened: Opened::Branch(roots),
            selected: selected.clone(),
            last_read_selected: selected,
            changed_files: changed_files.into(),
            shown: None,
        };
        (source, histories)
    }

    /// The file tree of the changed files, with the repos at the top in a workspace.
    pub fn files(&self) -> Files {
        let in_workspace = matches!(&self.opened, Opened::Branch(roots) if roots.iter().any(|root| root.name.is_some()));
        if in_workspace {
            Files::workspace(self.changed_files.clone())
        } else {
            Files::new(self.changed_files.clone())
        }
    }

    pub fn repos(&self) -> &Repos {
        &self.repos
    }

    pub fn changed_files(&self) -> &Rc<[ChangedFile]> {
        &self.changed_files
    }

    pub fn shown(&self) -> Option<&ChangedFile> {
        self.shown.as_ref().map(|shown| &shown.file)
    }

    pub fn first(&self) -> Option<usize> {
        Tree::new(&self.changed_files).first()
    }

    pub fn changed_on_disk(&self, change: DiskChange) -> ReadJob {
        self.read(match change {
            DiskChange::Files(paths) => Trigger::FilesChanged(paths),
            DiskChange::HeadMoved => Trigger::HeadMoved,
        })
    }

    /// Shown when the read is applied.
    pub fn select(&mut self, selected: Selected) -> ReadJob {
        self.selected = selected;
        self.read(Trigger::SelectionChanged)
    }

    /// After `rollback`, so the list keeps up.
    pub fn rolled_back(&self) -> ReadJob {
        self.read(Trigger::RolledBack)
    }

    pub fn source_reload(&self) -> ReadJob {
        self.read(Trigger::SourceReload)
    }

    fn read(&self, trigger: Trigger) -> ReadJob {
        ReadJob {
            opened: self.opened.clone(),
            selected: self.selected.clone(),
            trigger,
        }
    }

    pub fn apply(&mut self, read: Result<RepoRead, String>) -> Applied {
        let RepoRead {
            trigger,
            selected,
            repos,
            changed_files,
            histories,
        } = match read {
            Ok(read) => read,
            Err(error) => {
                self.selected = self.last_read_selected.clone();
                return Applied::Failed {
                    selected: self.selected.clone(),
                    brief: Notification::warning(error),
                };
            }
        };
        // Files are only counted when the working tree is read again as the same source. A commit doesn't change.
        let same_source = selected == self.last_read_selected && repos.reads_working_tree();
        let touched = match &trigger {
            Trigger::FilesChanged(paths) if same_source => {
                jetdiff_files::touched(&self.changed_files, &changed_files, paths)
            }
            Trigger::FilesChanged(_)
            | Trigger::HeadMoved
            | Trigger::SelectionChanged
            | Trigger::RolledBack
            | Trigger::SourceReload => 0,
        };
        // Another source starts from the top, also when the shown file is in it
        if selected != self.last_read_selected {
            self.shown = None;
        }
        let shown_path = self.shown().map(|file| file.path.clone());
        self.repos = repos;
        self.selected = selected.clone();
        self.last_read_selected = selected.clone();
        let changed = (*changed_files != *self.changed_files).then(|| {
            self.changed_files = changed_files.into();
            self.changed_files.clone()
        });
        // Within the same source the selected file is kept as long as it is included
        let file = shown_path
            .and_then(|path| self.changed_files.iter().position(|file| file.path == path))
            .or_else(|| self.first());
        let brief = match (trigger, touched) {
            (Trigger::SourceReload, _) => Some(Notification::reloaded()),
            (_, 0) => None,
            (_, 1) => Some(Notification::info("1 file changed")),
            (_, n) => Some(Notification::info(format!("{n} files changed"))),
        };
        Applied::Done {
            histories,
            selected,
            changed_files: changed,
            file,
            brief,
        }
    }

    pub fn load(&mut self, file: Option<usize>) -> Show {
        let Some(changed_file) = file.map(|i| self.changed_files[i].clone()) else {
            self.shown = None;
            return Show::Empty {
                pinned: Notification::info("No changed files"),
            };
        };
        let content = self.repos.read(&changed_file);
        self.show(changed_file, content)
    }

    fn show(&mut self, file: ChangedFile, content: Result<[String; 2], String>) -> Show {
        let can_rollback = self.repos.can_rollback();
        let shown = Some(ShownFile {
            file: file.clone(),
            content: content.clone(),
            can_rollback,
        });
        if shown == self.shown {
            return Show::Unchanged;
        }
        let same_file = self
            .shown()
            .is_some_and(|previous| previous.path == file.path);
        self.shown = shown;
        let (diff, pinned) = build_diff(&file, content);
        Show::Diff(Box::new(Shown {
            diff,
            pinned,
            paths: [file.left_side_path().to_owned(), file.path.clone()],
            can_rollback,
            same_file,
        }))
    }

    /// Run `rolled_back` afterwards, so the list keeps up.
    pub fn rollback(&mut self, request: &RollbackRequest) -> Option<Result<Show, String>> {
        let Some(ShownFile {
            file,
            content: Ok([left_side, _]),
            ..
        }) = self.shown.clone()
        else {
            return None;
        };
        Some(
            self.repos
                .rollback(&file, request.lines.clone(), &request.before)
                .map(|after| self.show(file, Ok([left_side, after]))),
        )
    }
}

/// The folder's own name, also for `.` and `..`.
fn folder_name(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests;
