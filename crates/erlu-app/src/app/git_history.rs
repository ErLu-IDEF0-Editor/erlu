use erlu_core::{Document, Id, read_document};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) struct Commit {
    id: String,
    subject: String,
}

impl Commit {
    pub(super) fn label(&self) -> String {
        let subject: String = self.subject.chars().take(88).collect();
        let suffix = if subject.len() < self.subject.len() {
            "…"
        } else {
            ""
        };
        format!("{} · {subject}{suffix}", &self.id[..12])
    }
}

#[derive(Clone)]
pub(super) struct ModelPath {
    directory: PathBuf,
    repository_path: String,
}

pub(super) struct History {
    pub(super) model: ModelPath,
    pub(super) commits: Vec<Commit>,
}

pub(super) type GitResult<T> = std::result::Result<T, GitError>;

#[derive(Debug)]
pub(super) struct GitError {
    pub(super) message: &'static str,
    pub(super) detail: String,
}

impl GitError {
    fn new(message: &'static str, detail: impl ToString) -> Self {
        Self {
            message,
            detail: detail.to_string(),
        }
    }
}

impl History {
    pub(super) fn load(file: &Path) -> GitResult<Self> {
        let basename = file
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| GitError::new("Git cannot read this model path.", file.display()))?;
        let directory = file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !directory.is_dir() {
            return Err(GitError::new(
                "Git cannot read this model path.",
                file.display(),
            ));
        }
        let prefix = git(
            directory,
            ["rev-parse", "--show-prefix"],
            "The model is outside a Git repository.",
        )?;
        let prefix = std::str::from_utf8(&prefix)
            .map_err(|e| GitError::new("Git cannot read this model path.", e))?;
        let prefix = prefix.strip_suffix('\n').unwrap_or(prefix);
        #[cfg(windows)]
        let prefix = prefix.strip_suffix('\r').unwrap_or(prefix);
        let output = git(
            directory,
            [
                "log",
                "--all",
                "--full-history",
                "--diff-merges=first-parent",
                "--no-renames",
                "--no-patch",
                "--diff-filter=AMT",
                "-z",
                "--format=%H%x00%s",
                "--",
                basename,
            ],
            "Could not read Git history.",
        )?;
        let mut fields = output
            .strip_suffix(&[0])
            .unwrap_or(&output)
            .split(|&byte| byte == 0)
            .take(if output.is_empty() { 0 } else { usize::MAX });
        let mut commits = Vec::new();
        while let Some(id) = fields.next() {
            let subject = fields.next().ok_or_else(|| {
                GitError::new("Could not read Git history.", "Incomplete commit record")
            })?;
            if !matches!(id.len(), 40 | 64) || !id.iter().all(u8::is_ascii_hexdigit) {
                return Err(GitError::new(
                    "Could not read Git history.",
                    "Invalid commit ID",
                ));
            }
            commits.push(Commit {
                id: String::from_utf8_lossy(id).into_owned(),
                subject: String::from_utf8_lossy(subject).into_owned(),
            });
        }
        Ok(Self {
            model: ModelPath {
                directory: directory.to_owned(),
                repository_path: format!("{prefix}{basename}"),
            },
            commits,
        })
    }

    pub(super) fn commit_id(&self, index: usize) -> String {
        self.commits[index].id.clone()
    }
}

impl ModelPath {
    pub(super) fn compare(&self, before: &str, after: &str) -> GitResult<ComparedCommits> {
        let left = self.read(before)?;
        if before == after {
            return Ok(ComparedCommits {
                right: left.clone(),
                left,
                id_collision: false,
            });
        }
        let right = self.read(after)?;
        let base = git(
            &self.directory,
            ["merge-base", "--all", before, after],
            "Could not determine the common Git ancestor.",
        )
        .ok()
        .and_then(|result| String::from_utf8(result).ok());
        let base = base
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.contains('\n'));
        let id_collision = if base.is_some_and(|base| base == before || base == after) {
            false
        } else {
            let first_new_id = base
                .and_then(|id| self.read(id).ok())
                .map_or(0, |doc| doc.id_sequence);
            let left_ids: BTreeSet<_> =
                object_ids(&left).filter(|&id| id >= first_new_id).collect();
            object_ids(&right).any(|id| left_ids.contains(&id))
        };
        Ok(ComparedCommits {
            left,
            right,
            id_collision,
        })
    }

    pub(super) fn read(&self, id: &str) -> GitResult<Document> {
        let bytes = git(
            &self.directory,
            [
                "cat-file",
                "blob",
                &format!("{id}:{}", self.repository_path),
            ],
            "Could not read the model at this commit.",
        )?;
        let model = std::str::from_utf8(&bytes)
            .map_err(|e| GitError::new("Could not read the model at this commit.", e))?;
        read_document(model)
            .map_err(|e| GitError::new("Could not read the model at this commit.", e))
    }
}

pub(super) struct ComparedCommits {
    pub(super) left: Document,
    pub(super) right: Document,
    pub(super) id_collision: bool,
}

fn object_ids(doc: &Document) -> impl Iterator<Item = Id> + '_ {
    doc.diagrams.values().flat_map(|d| {
        std::iter::once(d.id).chain(
            d.blocks
                .keys()
                .chain(d.arrows.keys())
                .chain(d.junctions.keys())
                .copied(),
        )
    })
}

fn git<const N: usize>(
    directory: &Path,
    arguments: [&str; N],
    failure: &'static str,
) -> GitResult<Vec<u8>> {
    let invocation_error = |error: io::Error| {
        if error.kind() == io::ErrorKind::NotFound {
            GitError::new(
                "Git is unavailable. Install it and make it available on PATH.",
                error,
            )
        } else {
            GitError::new(failure, error)
        }
    };
    let mut command = Command::new("git");
    command
        .current_dir(directory)
        .args(["--no-pager", "--no-optional-locks", "--literal-pathspecs"])
        .args(arguments)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let output = command.output().map_err(invocation_error)?;
    if !output.status.success() {
        return Err(GitError::new(
            failure,
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use erlu_core::{Engine, versions};
    use serde_json::json;
    use std::fs;

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Fixture {
        fn new() -> Option<Self> {
            if !Command::new("git")
                .arg("--version")
                .output()
                .ok()?
                .status
                .success()
            {
                return None;
            }
            let dir = std::env::temp_dir().join(format!("erlu-git-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&dir).unwrap();
            Some(Self(dir))
        }

        fn git<const N: usize>(&self, args: [&str; N]) -> String {
            String::from_utf8(git(&self.0, args, "test Git command failed").unwrap())
                .unwrap()
                .trim_end()
                .to_owned()
        }

        fn init(&self) {
            self.git(["init", "-q"]);
            self.git(["config", "user.name", "ERLU Test"]);
            self.git(["config", "user.email", "erlu-test@example.invalid"]);
            self.git(["config", "commit.gpgsign", "false"]);
        }

        fn save(&self, path: &Path, model: &Engine, message: &str) -> String {
            fs::write(path, model.serialize_document()).unwrap();
            self.git(["add", "--", path.to_str().unwrap()]);
            self.git(["-c", "core.hooksPath=.", "commit", "-q", "-m", message]);
            self.git(["rev-parse", "HEAD"])
        }
    }

    #[test]
    fn compares_commits_for_a_nested_model_without_touching_worktree() {
        let Some(repo) = Fixture::new() else { return };
        repo.init();
        let folder = repo.0.join("Business models");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("[order] model.idef0");
        let mut model = Engine::default();
        let before = repo.save(&path, &model, "Baseline");
        model
            .call("block_update", json!({"id":2,"title":"Review order"}), None)
            .unwrap();
        let after = repo.save(&path, &model, "Review");
        let unrelated = repo.0.join("other.txt");
        fs::write(unrelated, "unrelated").unwrap();
        repo.git(["add", "--", "other.txt"]);
        repo.git(["-c", "core.hooksPath=.", "commit", "-q", "-m", "Other file"]);
        let head = repo.git(["rev-parse", "HEAD"]);
        fs::write(&path, "Unsaved working tree edits").unwrap();
        let status = repo.git(["status", "--porcelain"]);

        let history = History::load(&path).unwrap();
        assert_eq!(
            history
                .commits
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            [&after, &before]
        );
        assert_eq!(history.commits[0].subject, "Review");
        let pair = history.model.compare(&before, &after).unwrap();
        assert!(!pair.id_collision);
        let diff = versions::compare(&pair.left, &pair.right, 1).unwrap();
        assert_eq!(
            diff.objects,
            vec![versions::Change {
                id: 2,
                object: versions::ObjectKind::Block,
                kind: versions::ChangeKind::Modified,
            }]
        );
        assert_git_dialog_draws_changes(path.to_str().unwrap(), &model);

        assert_eq!(repo.git(["rev-parse", "HEAD"]), head);
        assert_eq!(repo.git(["status", "--porcelain"]), status);
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "Unsaved working tree edits"
        );
    }

    fn assert_git_dialog_draws_changes(path: &str, model: &Engine) {
        use crate::app::{ErluApp, versions::VersionDialog};
        use eframe::egui::{self, Color32};
        use std::{
            sync::{Arc, Mutex},
            time::{Duration, Instant},
        };

        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = ErluApp::new(&cc, Arc::new(Mutex::new(model.clone())), false);
        app.dialogs.versions = Some(VersionDialog::git(model, path, &ctx));
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 900.),
                    )),
                    ..Default::default()
                },
                |ui| app.version_dialog(ui.ctx(), model),
            );
            let strokes = output.shapes.iter().filter(|item| matches!(&item.shape,
                egui::Shape::Rect(rect) if rect.stroke.color == Color32::from_rgb(147, 91, 0)
            )).count();
            output.textures_delta.clear();
            if strokes >= 2 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Both Git canvases must outline the modified block"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    #[test]
    fn reports_divergent_branches_that_reuse_object_ids() {
        let Some(repo) = Fixture::new() else { return };
        repo.init();
        let path = repo.0.join("model.idef0");
        let base_model = Engine::default();
        let base = repo.save(&path, &base_model, "Baseline");
        let mut model = base_model.clone();
        model
            .call(
                "block_create",
                json!({"pos":{"x":60,"y":0},"title":"Left function"}),
                None,
            )
            .unwrap();
        let left = repo.save(&path, &model, "Left branch");
        repo.git(["checkout", "-q", "-b", "alternate", &base]);
        let mut model = base_model;
        model
            .call(
                "block_create",
                json!({"pos":{"x":30,"y":0},"title":"Right function"}),
                None,
            )
            .unwrap();
        let right = repo.save(&path, &model, "Right branch");
        let history = History::load(&path).unwrap();
        assert_eq!(history.commits.len(), 3);
        assert!(history.model.compare(&left, &right).unwrap().id_collision);
        assert!(!history.model.compare(&base, &left).unwrap().id_collision);
    }

    #[test]
    fn includes_the_model_after_a_merge_commit() {
        let Some(repo) = Fixture::new() else { return };
        repo.init();
        let path = repo.0.join("model.idef0");
        let mut model = Engine::default();
        let base = repo.save(&path, &model, "Baseline");
        let original_branch = repo.git(["symbolic-ref", "--short", "HEAD"]);
        repo.git(["checkout", "-q", "-b", "alternate", &base]);
        model
            .call("block_update", json!({"id":2,"title":"Approved"}), None)
            .unwrap();
        repo.save(&path, &model, "Update model");
        repo.git(["checkout", "-q", &original_branch]);
        repo.git([
            "-c",
            "core.hooksPath=.",
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Merge model",
            "alternate",
        ]);
        let merged = repo.git(["rev-parse", "HEAD"]);
        let history = History::load(&path).unwrap();
        assert!(history.commits.iter().any(|commit| commit.id == merged));
        assert_eq!(
            history.model.read(&merged).unwrap().block(2).unwrap().title,
            "Approved"
        );
    }

    #[test]
    fn reports_an_untracked_model_and_invalid_historical_content() {
        let Some(repo) = Fixture::new() else { return };
        let path = repo.0.join("model.idef0");
        fs::write(&path, "invalid model").unwrap();
        let error = History::load(&path).err().unwrap();
        assert_eq!(error.message, "The model is outside a Git repository.");
        repo.init();
        assert!(History::load(&path).unwrap().commits.is_empty());
        repo.git(["add", "--", "model.idef0"]);
        repo.git([
            "-c",
            "core.hooksPath=.",
            "commit",
            "-q",
            "--allow-empty-message",
            "-m",
            "",
        ]);
        let history = History::load(&path).unwrap();
        assert_eq!(history.commits[0].subject, "");
        let error = history.model.read(&history.commit_id(0)).unwrap_err();
        assert_eq!(error.message, "Could not read the model at this commit.");
    }
}
