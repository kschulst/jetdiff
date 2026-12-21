//! A git repo in a temporary folder for the watcher tests, removed when dropped.

use std::path::PathBuf;
use std::process::Command;

use jetdiff_git::Repo;

pub(super) struct TempRepo(PathBuf);

impl TempRepo {
    pub(super) fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("jetdiff-app-watcher-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let temp_repo = Self(dir);
        temp_repo.git(&["init", "-q", "-b", "main"]);
        temp_repo.git(&["config", "user.email", "t@t"]);
        temp_repo.git(&["config", "user.name", "t"]);
        temp_repo
    }

    /// Local changes, since a watcher is only started on a source that reads the working tree.
    pub(super) fn repo(&self) -> Repo {
        Repo::local_changes(&self.0).unwrap()
    }

    pub(super) fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// With the folders on the way.
    pub(super) fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub(super) fn make_folder(&self, path: &str) {
        std::fs::create_dir_all(self.0.join(path)).unwrap();
    }

    /// A folder with what is in it.
    pub(super) fn remove(&self, path: &str) {
        std::fs::remove_dir_all(self.0.join(path)).unwrap();
    }

    pub(super) fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "c"]);
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
