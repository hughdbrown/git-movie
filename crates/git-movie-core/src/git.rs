//! Read-only access to a git repository through the `git` program.
//!
//! Only commands that never write to the repository are run (`log`, `show`,
//! `diff`, `ls-tree`, `grep`, `rev-parse`, `cat-file`, `symbolic-ref`). A
//! URL is cloned once, bare, into the workdir, and fetched on later runs:
//! the clone belongs to git-movie, never to the user.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

/// Largest file `show_file` returns; larger files are treated as unshowable.
pub const MAX_SHOW_BYTES: usize = 1024 * 1024;

/// A repository opened read-only.
#[derive(Debug)]
pub struct Repo {
    path: PathBuf,
    /// What the user named: a path or a URL. Recorded in front matter.
    spec: String,
    /// `(rev, path)` → line count, or `None` when absent. Ref checks repeat.
    line_counts: Mutex<HashMap<(String, String), Option<usize>>>,
    /// rev → whether it names a commit.
    commits: Mutex<HashMap<String, bool>>,
}

/// One file touched by a commit, from `--numstat`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    /// The path before a rename, when this change is one.
    pub old_path: Option<String>,
    /// `None` for binary files, which numstat reports as `-`.
    pub added: Option<u32>,
    pub deleted: Option<u32>,
}

/// One non-merge commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Unix seconds, author time.
    pub time: i64,
    pub subject: String,
    pub body: String,
    pub files: Vec<FileChange>,
}

impl Commit {
    pub fn short(&self) -> &str {
        &self.sha[..self.sha.len().min(7)]
    }
}

/// Which history to read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangeSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

fn looks_like_url(spec: &str) -> bool {
    spec.contains("://") || (spec.contains('@') && spec.contains(':') && !Path::new(spec).exists())
}

impl Repo {
    /// Open a local repository or clone/fetch a URL into `clones_dir`.
    pub fn open(spec: &str, clones_dir: &Path) -> Result<Repo> {
        let path = if looks_like_url(spec) {
            let dest = clones_dir.join(format!("{}.git", &crate::hash_str(spec)[..16]));
            if dest.exists() {
                run_git(
                    &dest,
                    &[
                        "fetch",
                        "--quiet",
                        "--prune",
                        "origin",
                        "+refs/heads/*:refs/heads/*",
                    ],
                )
                .with_context(|| format!("fetching {spec}"))?;
            } else {
                std::fs::create_dir_all(clones_dir)
                    .with_context(|| format!("creating {}", clones_dir.display()))?;
                let status = Command::new("git")
                    .args(["clone", "--quiet", "--bare", spec])
                    .arg(&dest)
                    .status()
                    .context("running git clone (is git installed?)")?;
                if !status.success() {
                    bail!("git clone --bare {spec} failed");
                }
            }
            dest
        } else {
            let path = PathBuf::from(spec);
            if !path.exists() {
                bail!("repository {spec} does not exist");
            }
            path
        };
        let repo = Repo {
            path,
            spec: spec.to_string(),
            line_counts: Mutex::new(HashMap::new()),
            commits: Mutex::new(HashMap::new()),
        };
        repo.git(&["rev-parse", "--git-dir"])
            .with_context(|| format!("{spec} is not a git repository"))?;
        Ok(repo)
    }

    /// The path or URL the user gave.
    pub fn spec(&self) -> &str {
        &self.spec
    }

    /// Run git with `args` and return stdout as text.
    pub fn git(&self, args: &[&str]) -> Result<String> {
        run_git(&self.path, args)
    }

    /// Whether the repo has at least one commit.
    pub fn has_commits(&self) -> bool {
        self.git(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
            .is_ok()
    }

    /// The branch HEAD points at, e.g. `main`.
    pub fn default_branch(&self) -> Result<String> {
        Ok(self
            .git(&["symbolic-ref", "--short", "HEAD"])?
            .trim()
            .to_string())
    }

    pub fn is_shallow(&self) -> bool {
        self.git(&["rev-parse", "--is-shallow-repository"])
            .map(|s| s.trim() == "true")
            .unwrap_or(false)
    }

    /// The full sha of a commit-ish, or an error naming it.
    pub fn resolve(&self, rev: &str) -> Result<String> {
        let spec = format!("{rev}^{{commit}}");
        Ok(self
            .git(&["rev-parse", "--verify", "--quiet", &spec])
            .map_err(|_| anyhow!("revision {rev:?} does not exist in {}", self.spec))?
            .trim()
            .to_string())
    }

    /// Whether `rev` names a commit.
    pub fn commit_exists(&self, rev: &str) -> bool {
        if let Some(hit) = self.commits.lock().expect("commit cache poisoned").get(rev) {
            return *hit;
        }
        let exists = self.resolve(rev).is_ok();
        self.commits
            .lock()
            .expect("commit cache poisoned")
            .insert(rev.to_string(), exists);
        exists
    }

    /// The text of `path` at `rev`: `None` when it does not exist, is binary,
    /// or is larger than [`MAX_SHOW_BYTES`].
    pub fn show_file(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let object = format!("{rev}:{path}");
        let Ok(size) = self.git(&["cat-file", "-s", &object]) else {
            return Ok(None);
        };
        if size.trim().parse::<usize>().unwrap_or(usize::MAX) > MAX_SHOW_BYTES {
            return Ok(None);
        }
        let bytes = run_git_bytes(&self.path, &["cat-file", "blob", &object])?;
        if bytes.contains(&0) {
            return Ok(None);
        }
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Number of lines in `path` at `rev`, or `None` when it does not exist
    /// (or cannot be shown). Cached: ref validation asks repeatedly.
    pub fn line_count(&self, rev: &str, path: &str) -> Result<Option<usize>> {
        let key = (rev.to_string(), path.to_string());
        if let Some(hit) = self
            .line_counts
            .lock()
            .expect("line cache poisoned")
            .get(&key)
        {
            return Ok(*hit);
        }
        let count = self.show_file(rev, path)?.map(|t| t.lines().count());
        self.line_counts
            .lock()
            .expect("line cache poisoned")
            .insert(key, count);
        Ok(count)
    }

    /// Every file path at `rev`.
    pub fn ls_files(&self, rev: &str) -> Result<Vec<String>> {
        Ok(self
            .git(&["ls-tree", "-r", "--name-only", rev])?
            .lines()
            .map(str::to_string)
            .collect())
    }

    /// Unified diff of `path` between two revisions.
    pub fn diff(&self, from: &str, to: &str, path: &str) -> Result<String> {
        self.git(&["diff", "--no-color", "-U3", "-M", from, to, "--", path])
    }

    /// The commits touching `path` (following renames), oldest first.
    pub fn file_history(&self, rev: &str, path: &str) -> Result<Vec<String>> {
        let out = self.git(&["log", "--follow", "--format=%H", rev, "--", path])?;
        let mut shas: Vec<String> = out.lines().map(str::to_string).collect();
        shas.reverse();
        Ok(shas)
    }

    /// Non-merge commits in `range`, oldest first, with numstat.
    pub fn log(&self, range: &RangeSpec) -> Result<Vec<Commit>> {
        let to = self.range_end(range)?;
        let rev = match &range.from {
            Some(from) => format!("{}..{to}", self.resolve(from)?),
            None => to,
        };
        let mut args: Vec<String> = vec![
            "log".into(),
            "--no-merges".into(),
            "--reverse".into(),
            "--numstat".into(),
            "-M".into(),
            format!(
                "--format={RECORD}%H{FIELD}%P{FIELD}%an{FIELD}%ae{FIELD}%at{FIELD}%s{FIELD}%b{FIELD}"
            ),
        ];
        if let Some(since) = &range.since {
            args.push(format!("--since={since}"));
        }
        if let Some(until) = &range.until {
            args.push(format!("--until={until}"));
        }
        args.push(rev);
        args.push("--".into());
        args.extend(range.paths.iter().cloned());
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        parse_log(&self.git(&argv)?)
    }

    /// Number of merge commits in `range`.
    pub fn merge_count(&self, range: &RangeSpec) -> Result<usize> {
        let to = self.range_end(range)?;
        let rev = match &range.from {
            Some(from) => format!("{}..{to}", self.resolve(from)?),
            None => to,
        };
        let mut args = vec!["rev-list".to_string(), "--merges".into(), "--count".into()];
        if let Some(since) = &range.since {
            args.push(format!("--since={since}"));
        }
        if let Some(until) = &range.until {
            args.push(format!("--until={until}"));
        }
        args.push(rev);
        let argv: Vec<&str> = args.iter().map(String::as_str).collect();
        Ok(self.git(&argv)?.trim().parse().unwrap_or(0))
    }

    /// The full sha the range ends at: `--to`, else `--branch`, else HEAD;
    /// with `--until`, the last commit on that line at or before the date.
    pub fn range_end(&self, range: &RangeSpec) -> Result<String> {
        let rev = range
            .to
            .as_deref()
            .or(range.branch.as_deref())
            .unwrap_or("HEAD");
        if !self.has_commits() {
            bail!("repository {} has no commits", self.spec);
        }
        let tip = self.resolve(rev)?;
        let Some(until) = &range.until else {
            return Ok(tip);
        };
        let before = self.git(&["rev-list", "-1", &format!("--until={until}"), &tip])?;
        match before.trim() {
            "" => bail!("no commits at or before --until {until} in {}", self.spec),
            sha => Ok(sha.to_string()),
        }
    }

    /// Count lines matching `pattern` (extended regex) per file at `rev`.
    pub fn grep_count(
        &self,
        rev: &str,
        pattern: &str,
        paths: &[String],
    ) -> Result<Vec<(String, usize)>> {
        let mut args = vec!["grep", "-c", "-I", "-E", pattern, rev, "--"];
        args.extend(paths.iter().map(String::as_str));
        // grep exits 1 when nothing matches: that is an empty answer.
        let out = match self.git(&args) {
            Ok(out) => out,
            Err(_) => return Ok(Vec::new()),
        };
        let prefix = format!("{rev}:");
        Ok(out
            .lines()
            .filter_map(|line| {
                let line = line.strip_prefix(&prefix).unwrap_or(line);
                let (path, count) = line.rsplit_once(':')?;
                Some((path.to_string(), count.parse().ok()?))
            })
            .collect())
    }
}

const RECORD: &str = "%x1e";
const FIELD: &str = "%x1f";

fn run_git(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&run_git_bytes(dir, args)?).into_owned())
}

fn run_git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.quotepath=off", "--no-pager"])
        .args(args)
        // Never take locks or refresh the index: this repository is not ours.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .output()
        .context("running git (is git installed and on PATH?)")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

/// Parse the output of the `log` format above.
fn parse_log(text: &str) -> Result<Vec<Commit>> {
    let mut commits = Vec::new();
    for record in text.split('\x1e').skip(1) {
        let mut fields = record.splitn(8, '\x1f');
        let mut next = |name: &str| {
            fields
                .next()
                .ok_or_else(|| anyhow!("git log record without {name}"))
        };
        let sha = next("sha")?.to_string();
        let parents = next("parents")?
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let author = next("author")?.to_string();
        let email = next("email")?.to_string();
        let time = next("time")?
            .trim()
            .parse()
            .context("git log author time")?;
        let subject = next("subject")?.to_string();
        let body = next("body")?.trim().to_string();
        let numstat = next("numstat").unwrap_or("");
        let files = numstat.lines().filter_map(parse_numstat_line).collect();
        commits.push(Commit {
            sha,
            parents,
            author,
            email,
            time,
            subject,
            body,
            files,
        });
    }
    Ok(commits)
}

fn parse_numstat_line(line: &str) -> Option<FileChange> {
    let mut parts = line.splitn(3, '\t');
    let added = parts.next()?;
    let deleted = parts.next()?;
    let path = parts.next()?;
    let (old_path, path) = split_rename(path);
    Some(FileChange {
        path,
        old_path,
        added: added.parse().ok(),
        deleted: deleted.parse().ok(),
    })
}

/// Expand numstat rename syntax: `a => b` and `dir/{x => y}/f`.
fn split_rename(path: &str) -> (Option<String>, String) {
    if let (Some(open), Some(close)) = (path.find('{'), path.find('}'))
        && let Some((old, new)) = path[open + 1..close].split_once(" => ")
    {
        let (prefix, suffix) = (&path[..open], &path[close + 1..]);
        let join = |mid: &str| format!("{prefix}{mid}{suffix}").replace("//", "/");
        return (Some(join(old)), join(new));
    }
    match path.split_once(" => ") {
        Some((old, new)) => (Some(old.to_string()), new.to_string()),
        None => (None, path.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_expand() {
        assert_eq!(
            split_rename("src/{a => b}/f.rs"),
            (Some("src/a/f.rs".into()), "src/b/f.rs".into())
        );
        assert_eq!(
            split_rename("src/{ => sub}/f.rs"),
            (Some("src/f.rs".into()), "src/sub/f.rs".into())
        );
        assert_eq!(
            split_rename("a.rs => b.rs"),
            (Some("a.rs".into()), "b.rs".into())
        );
        assert_eq!(split_rename("plain.rs"), (None, "plain.rs".into()));
    }

    #[test]
    fn binary_numstat() {
        let change = parse_numstat_line("-\t-\timg.png").unwrap();
        assert_eq!(change.added, None);
        assert_eq!(change.path, "img.png");
    }

    #[test]
    fn urls_are_detected() {
        assert!(looks_like_url("https://github.com/a/b"));
        assert!(looks_like_url("git@github.com:a/b.git"));
        assert!(!looks_like_url("."));
    }
}
