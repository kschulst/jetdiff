//! The folders git ignores in a repo, so a watcher can leave them out.

use std::path::PathBuf;

use crate::{Repo, git};

impl Repo {
    /// The folders that match an ignore pattern, from the root. Git never shows what is in them,
    /// since a file can't be included again under an ignored folder. A folder with tracked files
    /// isn't one of them, even when it matches.
    pub fn ignored_folders(&self) -> Result<Vec<PathBuf>, String> {
        let status = git(
            self.root(),
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--ignored=matching",
                "--untracked-files=normal",
                "--no-renames",
                "--ignore-submodules=all",
            ],
        )?;
        Ok(status
            .split_terminator('\0')
            .filter_map(|entry| entry.strip_prefix("!! "))
            .filter_map(|path| path.strip_suffix('/'))
            .map(|folder| self.root().join(folder))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::Repo;
    use crate::temp_repo::TempRepo;

    fn ignored_folders(temp_repo: &TempRepo) -> Vec<String> {
        let repo = Repo::local_changes(&temp_repo.0).unwrap();
        let mut folders: Vec<String> = repo
            .ignored_folders()
            .unwrap()
            .iter()
            .map(|folder| {
                let folder = folder.strip_prefix(repo.root()).unwrap();
                folder.to_string_lossy().into_owned()
            })
            .collect();
        folders.sort();
        folders
    }

    #[test]
    fn folders_that_match_an_ignore_pattern() {
        let temp_repo = TempRepo::new("ignored-folders");
        temp_repo.write(".gitignore", "node_modules/\n*.log\n");
        temp_repo.write("src/a.ts", "a\n");
        temp_repo.commit();
        temp_repo.write("node_modules/a/b.js", "b\n");
        temp_repo.write("new/node_modules/c.js", "c\n");
        temp_repo.write("logs/a.log", "a\n");
        assert_eq!(
            ignored_folders(&temp_repo),
            ["new/node_modules", "node_modules"]
        );
    }

    #[test]
    fn not_a_folder_with_tracked_files() {
        let temp_repo = TempRepo::new("ignored-with-tracked");
        temp_repo.write(".gitignore", "dist/\n");
        temp_repo.write("dist/kept.js", "a\n");
        temp_repo.git(&["add", ".gitignore"]);
        temp_repo.git(&["add", "--force", "dist/kept.js"]);
        temp_repo.git(&["commit", "-q", "-m", "c"]);
        temp_repo.write("dist/built.js", "b\n");
        assert!(ignored_folders(&temp_repo).is_empty());
    }
}
