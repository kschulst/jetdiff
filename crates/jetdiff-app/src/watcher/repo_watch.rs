//! One repo's watch: the folders git doesn't ignore, and the git folders. A folder that comes or
//! goes, or a changed `.gitignore`, gives the folders again.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;

use jetdiff_git::{GitDirs, Repo};
use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{
    ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _, WatcherKind,
};

use super::Pending;
use super::folders::Folders;

enum Message {
    FoldersChanged,
    Stop,
}

/// The watch stops when it is dropped.
pub(super) struct RepoWatch {
    messages: Sender<Message>,
}

impl RepoWatch {
    pub(super) fn new(repo: &Repo, pending: Arc<Mutex<Pending>>) -> Result<Self, String> {
        let git_dirs = repo.git_dirs()?;
        let folders = Folders::read(repo)?;
        let (messages, received) = mpsc::channel();
        let handler = Handler {
            dot_git: repo.root().join(".git"),
            git_dirs: git_dirs.clone(),
            folders: Arc::new(RwLock::new(folders.clone())),
            pending,
            messages: messages.clone(),
        };
        let shared_folders = handler.folders.clone();
        let mut watcher = notify::recommended_watcher(move |event| handler.handle(event))
            .map_err(|e| e.to_string())?;
        for tree in trees(repo.root(), &git_dirs) {
            watch(&mut watcher, &tree, RecursiveMode::Recursive)?;
        }
        if watches_each_folder() {
            for folder in folders.watched() {
                watch(&mut watcher, folder, RecursiveMode::NonRecursive)?;
            }
        }
        let repo = repo.clone();
        thread::Builder::new()
            .name("jetdiff-watcher".into())
            .spawn(move || watch_folders_again(watcher, &repo, &shared_folders, &received))
            .map_err(|e| e.to_string())?;
        Ok(Self { messages })
    }
}

impl Drop for RepoWatch {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
    }
}

/// inotify adds a watch for every folder, also in a recursive watch, so it only gets the folders
/// git doesn't ignore. The other backends watch a tree as one, and their events from ignored
/// folders are left out instead.
fn watches_each_folder() -> bool {
    RecommendedWatcher::kind() == WatcherKind::Inotify
}

/// The folders watched as a tree: the git folders, and the root where a tree is one watch. In a
/// worktree the git folders are outside the root.
fn trees(root: &Path, git_dirs: &GitDirs) -> Vec<PathBuf> {
    let mut trees = if watches_each_folder() {
        Vec::new()
    } else {
        vec![root.to_owned()]
    };
    for folder in git_dirs.folders() {
        if !trees.iter().any(|tree| folder.starts_with(tree)) {
            trees.push(folder.to_owned());
        }
    }
    trees
}

/// A folder can be removed between reading the folders and watching it.
fn watch(
    watcher: &mut RecommendedWatcher,
    folder: &Path,
    mode: RecursiveMode,
) -> Result<(), String> {
    match watcher.watch(folder, mode) {
        Err(e) if matches!(e.kind, ErrorKind::PathNotFound) => Ok(()),
        result => result.map_err(|e| e.to_string()),
    }
}

/// On its own thread, since the watcher can't be changed from its own events, and reading the
/// folders waits for git. It owns the watcher, so the watch stops when it does.
fn watch_folders_again(
    mut watcher: RecommendedWatcher,
    repo: &Repo,
    folders: &RwLock<Folders>,
    received: &Receiver<Message>,
) {
    while let Ok(Message::FoldersChanged) = received.recv() {
        // Making a folder with folders in it gives a message for each
        if received
            .try_iter()
            .any(|message| matches!(message, Message::Stop))
        {
            return;
        }
        let Ok(now) = Folders::read(repo) else {
            continue;
        };
        let before = std::mem::replace(&mut *folders.write().unwrap(), now.clone());
        if watches_each_folder() {
            for gone in before.not_in(&now) {
                let _ = watcher.unwatch(gone);
            }
            // Also those watched before: inotify watches the folder and not the path, so a folder
            // that is removed and made again is no longer watched
            for folder in now.watched() {
                let _ = watch(&mut watcher, folder, RecursiveMode::NonRecursive);
            }
        }
    }
}

struct Handler {
    /// The `.git` file of a worktree.
    dot_git: PathBuf,
    git_dirs: GitDirs,
    folders: Arc<RwLock<Folders>>,
    pending: Arc<Mutex<Pending>>,
    messages: Sender<Message>,
}

impl Handler {
    /// The git folders are left out, since git itself writes there when we read, except for HEAD
    /// and the current branch. So are the folders git ignores, since git never shows their files.
    fn handle(&self, event: notify::Result<Event>) {
        let Ok(event) = event else { return };
        // inotify reports reads, and our own reading would cause a new source autoreload
        if event.kind.is_access() {
            return;
        }
        let changes_folders = self.changes_folders(&event);
        let (git_paths, paths): (Vec<_>, Vec<_>) = event
            .paths
            .into_iter()
            .partition(|path| path.starts_with(&self.dot_git) || self.git_dirs.contains(path));
        let paths: Vec<PathBuf> = {
            let folders = self.folders.read().unwrap();
            paths
                .into_iter()
                .filter(|path| !folders.ignores(path))
                .collect()
        };
        if !paths.is_empty() && (changes_folders || paths.iter().any(|path| is_gitignore(path))) {
            let _ = self.messages.send(Message::FoldersChanged);
        }
        let head_moved = !git_paths.is_empty() && self.git_dirs.head_moved(&git_paths);
        if paths.is_empty() && !head_moved {
            return;
        }
        self.pending.lock().unwrap().add(paths, head_moved);
    }

    /// A folder that comes or goes can be ignored, and on inotify it is watched by itself.
    fn changes_folders(&self, event: &Event) -> bool {
        match event.kind {
            EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => true,
            EventKind::Modify(ModifyKind::Name(_)) => {
                let folders = self.folders.read().unwrap();
                event
                    .paths
                    .iter()
                    .any(|path| path.is_dir() || folders.watches(path))
            }
            _ => false,
        }
    }
}

fn is_gitignore(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == ".gitignore")
}
