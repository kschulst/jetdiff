//! The folders to watch in a repo: those git doesn't ignore, without other repos inside it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use jetdiff_git::Repo;

#[derive(Clone)]
pub(super) struct Folders {
    /// From git, so the ignore rules are git's own.
    ignored: HashSet<PathBuf>,
    watched: HashSet<PathBuf>,
}

impl Folders {
    pub(super) fn read(repo: &Repo) -> Result<Self, String> {
        let ignored: HashSet<PathBuf> = repo.ignored_folders()?.into_iter().collect();
        let watched = walk(repo.root(), &ignored);
        Ok(Self { ignored, watched })
    }

    /// Whether `path` is a folder git ignores, or in one.
    pub(super) fn ignores(&self, path: &Path) -> bool {
        path.ancestors().any(|folder| self.ignored.contains(folder))
    }

    pub(super) fn watches(&self, folder: &Path) -> bool {
        self.watched.contains(folder)
    }

    pub(super) fn watched(&self) -> impl Iterator<Item = &Path> {
        self.watched.iter().map(PathBuf::as_path)
    }

    /// The watched folders that `other` doesn't watch.
    pub(super) fn not_in<'a>(&'a self, other: &'a Folders) -> impl Iterator<Item = &'a Path> {
        self.watched().filter(|folder| !other.watches(folder))
    }
}

/// `.git` is watched as a tree by itself. A folder with a `.git` of its own is another repo, a
/// worktree or a submodule, whose files git doesn't show. Symlinks aren't followed, since git keeps
/// the link and not what it points to.
fn walk(root: &Path, ignored: &HashSet<PathBuf>) -> HashSet<PathBuf> {
    let mut watched = HashSet::new();
    let mut unread = vec![root.to_owned()];
    while let Some(folder) = unread.pop() {
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_folder = entry.file_type().is_ok_and(|file_type| file_type.is_dir());
                if is_folder
                    && entry.file_name() != ".git"
                    && !ignored.contains(&path)
                    && !path.join(".git").exists()
                {
                    unread.push(path);
                }
            }
        }
        watched.insert(folder);
    }
    watched
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watcher::temp_repo::TempRepo;

    fn watched(repo: &Repo, folders: &Folders) -> Vec<String> {
        let mut watched: Vec<String> = folders
            .watched()
            .map(|folder| {
                let folder = folder.strip_prefix(repo.root()).unwrap();
                folder.to_string_lossy().into_owned()
            })
            .collect();
        watched.sort();
        watched
    }

    #[test]
    fn leaves_out_ignored_folders_and_other_repos() {
        let temp_repo = TempRepo::new("folders");
        temp_repo.write(".gitignore", "node_modules/\n");
        temp_repo.write("src/deep/a.ts", "a\n");
        temp_repo.commit();
        temp_repo.write("node_modules/package/b.js", "b\n");
        temp_repo.write("other/c.ts", "c\n");
        temp_repo.git(&["init", "-q", "other"]);
        let repo = temp_repo.repo();
        let folders = Folders::read(&repo).unwrap();
        assert_eq!(watched(&repo, &folders), ["", "src", "src/deep"]);
        assert!(folders.ignores(&repo.root().join("node_modules/package/b.js")));
        assert!(!folders.ignores(&repo.root().join("src/deep/a.ts")));
    }

    #[test]
    fn keeps_an_ignored_folder_with_tracked_files() {
        let temp_repo = TempRepo::new("folders-tracked");
        temp_repo.write(".gitignore", "dist/\n");
        temp_repo.write("dist/kept.js", "a\n");
        temp_repo.git(&["add", ".gitignore"]);
        temp_repo.git(&["add", "--force", "dist/kept.js"]);
        temp_repo.git(&["commit", "-q", "-m", "c"]);
        let repo = temp_repo.repo();
        let folders = Folders::read(&repo).unwrap();
        assert_eq!(watched(&repo, &folders), ["", "dist"]);
    }
}
