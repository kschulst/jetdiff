//! Collects changed paths, and whether HEAD moved, until it has been quiet. The UI asks with `take`.
//! In a workspace each repo is watched, and the paths get the repo's name in front.

mod folders;
mod repo_watch;
#[cfg(test)]
mod temp_repo;

use std::mem;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::repos::Repos;
use repo_watch::RepoWatch;

/// A save step gives many events close together.
const QUIET: Duration = Duration::from_millis(300);
/// Reports even if something writes all the time, like a build.
const MAX_WAIT: Duration = Duration::from_secs(2);
pub const POLL: Duration = Duration::from_millis(100);

#[derive(Default)]
struct Pending {
    paths: Vec<PathBuf>,
    head_moved: bool,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Pending {
    fn ready(&self, now: Instant) -> bool {
        match (self.first, self.last) {
            (Some(first), Some(last)) => now - last >= QUIET || now - first >= MAX_WAIT,
            _ => false,
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>, head_moved: bool) {
        let now = Instant::now();
        self.paths.extend(paths);
        self.head_moved |= head_moved;
        self.first.get_or_insert(now);
        self.last = Some(now);
    }
}

/// What the watcher saw.
#[derive(Debug, PartialEq, Eq)]
pub enum DiskChange {
    /// Relative to the root, with `/` as separator, as git writes them. In a workspace with the
    /// repo's name in front.
    Files(Vec<String>),
    /// A commit, amend, reset or rebase. Files that changed at the same time are read too.
    HeadMoved,
}

pub struct Watcher {
    /// Each repo's root, with its name in a workspace.
    roots: Vec<(Option<String>, PathBuf)>,
    pending: Arc<Mutex<Pending>>,
    _repo_watches: Vec<RepoWatch>,
}

impl Watcher {
    pub fn new(repos: &Repos) -> Result<Self, String> {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let mut roots = Vec::new();
        let mut repo_watches = Vec::new();
        for (name, repo) in repos.each() {
            repo_watches.push(RepoWatch::new(repo, pending.clone())?);
            roots.push((name.map(str::to_owned), repo.root().to_owned()));
        }
        Ok(Self {
            roots,
            pending,
            _repo_watches: repo_watches,
        })
    }

    pub fn take(&self) -> Option<DiskChange> {
        let pending = {
            let mut pending = self.pending.lock().unwrap();
            if !pending.ready(Instant::now()) {
                return None;
            }
            mem::take(&mut *pending)
        };
        Some(if pending.head_moved {
            DiskChange::HeadMoved
        } else {
            DiskChange::Files(relative(&self.roots, pending.paths))
        })
    }
}

/// With `/` as separator, as git writes them, and the repo's name in front in a workspace.
fn relative(roots: &[(Option<String>, PathBuf)], paths: Vec<PathBuf>) -> Vec<String> {
    let mut rel: Vec<String> = paths
        .iter()
        .filter_map(|path| {
            roots.iter().find_map(|(name, root)| {
                let path = path.strip_prefix(root).ok()?.to_str()?;
                let path = path.replace(std::path::MAIN_SEPARATOR, "/");
                Some(match name {
                    Some(name) => format!("{name}/{path}"),
                    None => path,
                })
            })
        })
        .collect();
    rel.sort();
    rel.dedup();
    rel
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use temp_repo::TempRepo;

    /// Long enough for a busy CI machine.
    const WAIT_FOR_CHANGE: Duration = Duration::from_secs(10);

    /// The paths in the next change, once it has been quiet.
    fn next_change(watcher: &Watcher) -> Vec<String> {
        let deadline = Instant::now() + WAIT_FOR_CHANGE;
        loop {
            match watcher.take() {
                Some(DiskChange::Files(paths)) => return paths,
                Some(DiskChange::HeadMoved) => panic!("HEAD didn't move"),
                None => {
                    assert!(Instant::now() < deadline, "no change");
                    std::thread::sleep(POLL);
                }
            }
        }
    }

    #[test]
    fn leaves_out_changes_in_ignored_folders() {
        let temp_repo = TempRepo::new("ignored");
        temp_repo.write(".gitignore", "node_modules/\n");
        temp_repo.write("src/a.ts", "a\n");
        temp_repo.commit();
        temp_repo.write("node_modules/package/b.js", "b\n");
        let watcher = Watcher::new(&Repos::one(temp_repo.repo())).unwrap();
        temp_repo.write("node_modules/package/b.js", "changed\n");
        temp_repo.write("src/a.ts", "changed\n");
        assert_eq!(next_change(&watcher), ["src/a.ts"]);
    }

    #[test]
    fn watches_a_folder_that_is_made() {
        let temp_repo = TempRepo::new("made");
        temp_repo.write("src/a.ts", "a\n");
        temp_repo.commit();
        let watcher = Watcher::new(&Repos::one(temp_repo.repo())).unwrap();
        temp_repo.make_folder("src/new");
        assert_eq!(next_change(&watcher), ["src/new"]);
        temp_repo.write("src/new/b.ts", "b\n");
        assert_eq!(next_change(&watcher), ["src/new/b.ts"]);
    }

    #[test]
    fn watches_a_folder_that_is_removed_and_made_again() {
        let temp_repo = TempRepo::new("made-again");
        temp_repo.write("src/a.ts", "a\n");
        temp_repo.commit();
        let watcher = Watcher::new(&Repos::one(temp_repo.repo())).unwrap();
        temp_repo.remove("src");
        temp_repo.make_folder("src");
        assert_eq!(next_change(&watcher), ["src", "src/a.ts"]);
        temp_repo.write("src/b.ts", "b\n");
        assert_eq!(next_change(&watcher), ["src/b.ts"]);
    }

    #[test]
    fn watches_a_folder_that_is_no_longer_ignored() {
        let temp_repo = TempRepo::new("no-longer-ignored");
        temp_repo.write(".gitignore", "out/\n");
        temp_repo.write("src/a.ts", "a\n");
        temp_repo.commit();
        temp_repo.write("out/a.txt", "a\n");
        let watcher = Watcher::new(&Repos::one(temp_repo.repo())).unwrap();
        temp_repo.write(".gitignore", "");
        assert_eq!(next_change(&watcher), [".gitignore"]);
        temp_repo.write("out/b.txt", "b\n");
        assert_eq!(next_change(&watcher), ["out/b.txt"]);
    }

    #[test]
    fn waits_until_quiet() {
        let t0 = Instant::now();
        let mut p = Pending::default();
        assert!(!p.ready(t0));
        p.first = Some(t0);
        p.last = Some(t0);
        assert!(!p.ready(t0 + QUIET / 2));
        assert!(p.ready(t0 + QUIET));
        p.last = Some(t0 + MAX_WAIT - QUIET / 2);
        assert!(!p.ready(t0 + MAX_WAIT - POLL));
        assert!(p.ready(t0 + MAX_WAIT));
    }

    #[test]
    fn paths_relative_to_root() {
        let root = Path::new("/r");
        let paths = vec![
            "/r/b/x.rs".into(),
            "/other/y".into(),
            "/r/a.rs".into(),
            "/r/a.rs".into(),
        ];
        assert_eq!(relative(&[(None, root.into())], paths), ["a.rs", "b/x.rs"]);
    }

    #[test]
    fn paths_in_a_workspace_get_the_repo_name() {
        let roots = [
            (Some("api".to_owned()), PathBuf::from("/w/api")),
            (Some("web".to_owned()), PathBuf::from("/w/web")),
        ];
        let paths = vec!["/w/web/a.ts".into(), "/w/api/b.rs".into(), "/w/c".into()];
        assert_eq!(relative(&roots, paths), ["api/b.rs", "web/a.ts"]);
    }
}
