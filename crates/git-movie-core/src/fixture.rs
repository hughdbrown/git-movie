//! A small, deterministic repository built on demand, for tests and for
//! trying the pipeline without a real project. Fixed dates and authors
//! make every commit sha the same on every machine.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

const START: i64 = 1_704_103_200; // 2024-01-01 10:00 UTC
const DAY: i64 = 86_400;

fn git(dir: &Path, time: i64, author: &str, args: &[&str]) -> Result<()> {
    let date = format!("{time} +0000");
    let email = format!("{}@example.com", author.to_lowercase());
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", author)
        .env("GIT_AUTHOR_EMAIL", &email)
        .env("GIT_COMMITTER_NAME", author)
        .env("GIT_COMMITTER_EMAIL", &email)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .context("running git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

fn write(dir: &Path, path: &str, content: &str) -> Result<()> {
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&full, content).with_context(|| format!("writing {}", full.display()))
}

fn lines(prefix: &str, count: usize) -> String {
    (0..count).map(|i| format!("{prefix} {i}\n")).collect()
}

const LINEAR_SEARCH: &str = r#"//! Look words up in the index.

/// Find `word` by scanning every entry.
pub fn find(index: &[String], word: &str) -> Option<usize> {
    for (i, entry) in index.iter().enumerate() {
        if entry == word {
            return Some(i);
        }
    }
    None
}
"#;

const BINARY_SEARCH: &str = r#"//! Look words up in the index.

/// Find `word` by halving the sorted index until it is found.
pub fn find(index: &[String], word: &str) -> Option<usize> {
    let (mut low, mut high) = (0, index.len());
    while low < high {
        let mid = low + (high - low) / 2;
        match index[mid].as_str().cmp(word) {
            std::cmp::Ordering::Equal => return Some(mid),
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
        }
    }
    None
}

/// Entries must stay sorted for `find` to work.
pub fn insert(index: &mut Vec<String>, word: String) {
    let at = index.partition_point(|entry| entry < &word);
    index.insert(at, word);
}
"#;

/// Build the fixture in `dir` (which must exist and be empty).
///
/// The story: "wordbook", a word-index library. Weeks 0-15 build the
/// index with a linear search; in week 16 the search becomes a binary
/// search; from week 18 the work pivots to a web server, with a burst on
/// docs in week 28; the old CLI is removed in week 32.
pub fn build(dir: &Path) -> Result<()> {
    git(
        dir,
        START,
        "Ann",
        &["init", "--quiet", "--initial-branch=main"],
    )?;
    let mut day = 0i64;
    let commit = |dir: &Path, author: &str, message: &str, day: i64| -> Result<()> {
        let time = START + day * DAY;
        git(dir, time, author, &["add", "-A"])?;
        git(dir, time, author, &["commit", "--quiet", "-m", message])
    };

    write(
        dir,
        "README.md",
        "# wordbook\n\nA small library that keeps an index of words and finds them.\n",
    )?;
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"wordbook\"\nversion = \"0.1.0\"\ndescription = \"A word index library\"\n\n[dependencies]\n",
    )?;
    write(dir, "src/index/search.rs", LINEAR_SEARCH)?;
    commit(
        dir,
        "Ann",
        "feat(index): add the word index with a linear search",
        day,
    )?;

    for week in 1..16 {
        day = week * 7;
        write(
            dir,
            "src/index/store.rs",
            &lines("// index store entry", 20 + week as usize * 12),
        )?;
        commit(
            dir,
            "Ann",
            &format!("feat(index): grow the index store, step {week}"),
            day,
        )?;
        write(
            dir,
            "src/cli/main.rs",
            &lines("// cli command", 10 + week as usize * 3),
        )?;
        commit(
            dir,
            "Bob",
            &format!("feat(cli): add index command {week} (#{week})"),
            day + 2,
        )?;
    }

    day = 16 * 7;
    write(dir, "src/index/search.rs", BINARY_SEARCH)?;
    commit(
        dir,
        "Ann",
        "perf(index): replace the linear search with a binary search",
        day,
    )?;
    write(
        dir,
        "Cargo.toml",
        "[package]\nname = \"wordbook\"\nversion = \"0.2.0\"\ndescription = \"A word index library and server\"\n\n[dependencies]\ntiny_http = \"0.12\"\n",
    )?;
    commit(
        dir,
        "Bob",
        "build: add tiny_http for the coming server",
        day + 3,
    )?;

    for week in 18..32 {
        day = week * 7;
        write(
            dir,
            "src/server/routes.rs",
            &lines("// server route", 30 + (week as usize - 18) * 25),
        )?;
        commit(
            dir,
            "Bob",
            &format!("feat(server): add route group {}", week - 17),
            day,
        )?;
        write(
            dir,
            "src/server/handlers.rs",
            &lines("// request handler", 20 + (week as usize - 18) * 18),
        )?;
        commit(
            dir,
            "Cy",
            &format!("feat(server): handle requests for group {}", week - 17),
            day + 1,
        )?;
        if week == 28 {
            write(dir, "docs/guide.md", &lines("Guide paragraph", 600))?;
            commit(dir, "Cy", "docs: write the full server guide", day + 3)?;
            write(dir, "docs/api.md", &lines("API entry", 500))?;
            commit(dir, "Cy", "docs: document every endpoint", day + 4)?;
        }
    }

    day = 32 * 7;
    std::fs::remove_dir_all(dir.join("src/cli")).context("removing src/cli")?;
    write(
        dir,
        "README.md",
        "# wordbook\n\nA word index with an HTTP server: store words, and look them up over the network.\n",
    )?;
    commit(
        dir,
        "Bob",
        "refactor!: remove the CLI, the server replaces it",
        day,
    )?;
    write(dir, "src/server/routes.rs", &lines("// server route", 400))?;
    commit(dir, "wip", "wip", day + 2)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{RangeSpec, Repo};

    #[test]
    fn builds_the_same_history_every_time() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        build(a.path()).unwrap();
        build(b.path()).unwrap();
        let clones = tempfile::tempdir().unwrap();
        let head = |dir: &Path| {
            Repo::open(dir.to_str().unwrap(), clones.path())
                .unwrap()
                .resolve("HEAD")
                .unwrap()
        };
        assert_eq!(head(a.path()), head(b.path()));
        let repo = Repo::open(a.path().to_str().unwrap(), clones.path()).unwrap();
        let commits = repo.log(&RangeSpec::default()).unwrap();
        assert_eq!(commits.len(), 65);
        assert_eq!(
            commits[0].subject,
            "feat(index): add the word index with a linear search"
        );
        assert!(
            commits[0]
                .files
                .iter()
                .any(|f| f.path == "src/index/search.rs")
        );
        assert_eq!(repo.default_branch().unwrap(), "main");
    }

    #[test]
    fn ranges_select_by_revision_date_and_path() {
        let dir = tempfile::tempdir().unwrap();
        build(dir.path()).unwrap();
        let clones = tempfile::tempdir().unwrap();
        let repo = Repo::open(dir.path().to_str().unwrap(), clones.path()).unwrap();
        let all = repo.log(&RangeSpec::default()).unwrap();
        let binary = all
            .iter()
            .find(|c| c.subject.starts_with("perf(index)"))
            .unwrap();

        // --from is exclusive, --to inclusive.
        let after = RangeSpec {
            from: Some(binary.sha.clone()),
            ..RangeSpec::default()
        };
        assert_eq!(repo.log(&after).unwrap().len(), 33);
        let up_to = RangeSpec {
            to: Some(binary.sha.clone()),
            ..RangeSpec::default()
        };
        assert_eq!(repo.log(&up_to).unwrap().last().unwrap().sha, binary.sha);
        assert_eq!(repo.range_end(&up_to).unwrap(), binary.sha);

        // --until also moves the end of the range: the state "at the end"
        // is the state at that date, not at HEAD.
        let early = RangeSpec {
            until: Some("2024-03-01".to_string()),
            ..RangeSpec::default()
        };
        let commits = repo.log(&early).unwrap();
        assert_eq!(commits.len(), 17);
        assert_eq!(repo.range_end(&early).unwrap(), commits.last().unwrap().sha);
        assert!(
            repo.show_file(&repo.range_end(&early).unwrap(), "src/server/routes.rs")
                .unwrap()
                .is_none()
        );
        let too_early = RangeSpec {
            until: Some("2020-01-01".to_string()),
            ..RangeSpec::default()
        };
        assert!(
            repo.range_end(&too_early)
                .unwrap_err()
                .to_string()
                .contains("no commits at or before")
        );

        // --path keeps only commits touching it.
        let docs = RangeSpec {
            paths: vec!["docs".to_string()],
            ..RangeSpec::default()
        };
        assert_eq!(repo.log(&docs).unwrap().len(), 2);
        assert!(
            repo.resolve("no-such-rev")
                .unwrap_err()
                .to_string()
                .contains("does not exist")
        );
    }
}
