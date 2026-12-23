//! The repos a repo source is read from: one repo, or repos in a workspace. In a workspace each
//! repo's paths start with its folder name, so the repos share one file tree.

use std::ops::Range;
use std::path::PathBuf;
use std::thread;

use jetdiff_files::ChangedFile;
use jetdiff_git::Repo;

#[derive(Clone)]
pub struct Repos {
    members: Vec<Member>,
}

#[derive(Clone)]
struct Member {
    /// The folder name in a workspace, in front of the paths. `None` for the only repo.
    name: Option<String>,
    repo: Repo,
}

impl Repos {
    pub fn one(repo: Repo) -> Self {
        Self::new(vec![(None, repo)])
    }

    pub(crate) fn new(members: Vec<(Option<String>, Repo)>) -> Self {
        let members = members
            .into_iter()
            .map(|(name, repo)| Member { name, repo })
            .collect();
        Self { members }
    }

    /// Each repo, with its folder name in a workspace.
    pub fn each(&self) -> impl Iterator<Item = (Option<&str>, &Repo)> {
        self.members
            .iter()
            .map(|member| (member.name.as_deref(), &member.repo))
    }

    /// The folder names of the repos.
    pub fn name(&self) -> String {
        let names: Vec<&str> = self
            .members
            .iter()
            .map(|member| member.repo.name())
            .collect();
        names.join(", ")
    }

    /// Branch and Local changes can change while they are shown; a commit can't.
    pub fn reads_working_tree(&self) -> bool {
        self.members
            .iter()
            .all(|member| member.repo.reads_working_tree())
    }

    /// The repo when the repo source is a PR, which is always one repo.
    pub fn pull_request(&self) -> Option<&Repo> {
        match self.members.as_slice() {
            [member] if member.repo.as_pull_request().is_some() => Some(&member.repo),
            _ => None,
        }
    }

    pub fn can_rollback(&self) -> bool {
        self.members.iter().all(|member| member.repo.can_rollback())
    }

    /// The repos are read at the same time, since each read waits for git.
    pub fn changed_files(&self) -> Result<Vec<ChangedFile>, String> {
        let per_repo: Vec<Result<Vec<ChangedFile>, String>> = thread::scope(|s| {
            let reads: Vec<_> = self
                .members
                .iter()
                .map(|member| s.spawn(|| member.changed_files()))
                .collect();
            reads.into_iter().map(|read| read.join().unwrap()).collect()
        });
        let mut changed_files = Vec::new();
        for files in per_repo {
            changed_files.extend(files?);
        }
        Ok(changed_files)
    }

    pub fn read(&self, file: &ChangedFile) -> Result<[String; 2], String> {
        let (repo, file) = self.repo_of(file)?;
        repo.read(&file)
    }

    pub fn rollback(
        &self,
        file: &ChangedFile,
        lines: [Range<usize>; 2],
        before: &str,
    ) -> Result<String, String> {
        let (repo, file) = self.repo_of(file)?;
        repo.rollback(&file, lines, before)
    }

    /// Where a path in the file tree is on disk.
    pub fn on_disk(&self, path: &str) -> Option<PathBuf> {
        self.members.iter().find_map(|member| {
            let within = match &member.name {
                Some(name) => path.strip_prefix(name.as_str())?.strip_prefix('/')?,
                None => path,
            };
            Some(member.repo.root().join(within))
        })
    }

    /// The repo the file is in, and the file with its path in that repo.
    fn repo_of(&self, file: &ChangedFile) -> Result<(&Repo, ChangedFile), String> {
        self.members
            .iter()
            .find_map(|member| Some((&member.repo, member.within(file)?)))
            .ok_or_else(|| format!("{}: not in any repo", file.path))
    }
}

impl Member {
    fn changed_files(&self) -> Result<Vec<ChangedFile>, String> {
        let files = self.repo.changed_files()?;
        Ok(match &self.name {
            Some(name) => files
                .into_iter()
                .map(|file| ChangedFile {
                    path: format!("{name}/{}", file.path),
                    renamed_from: file.renamed_from.map(|from| format!("{name}/{from}")),
                    status: file.status,
                })
                .collect(),
            None => files,
        })
    }

    /// The file with the repo's name taken off its paths, if it is in this repo.
    fn within(&self, file: &ChangedFile) -> Option<ChangedFile> {
        let Some(name) = &self.name else {
            return Some(file.clone());
        };
        let prefix = format!("{name}/");
        let path = file.path.strip_prefix(&prefix)?;
        let renamed_from = match &file.renamed_from {
            Some(from) => Some(from.strip_prefix(&prefix)?.to_owned()),
            None => None,
        };
        Some(ChangedFile {
            path: path.to_owned(),
            renamed_from,
            status: file.status,
        })
    }
}
