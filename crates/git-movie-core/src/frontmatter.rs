//! YAML front matter (`---` fenced) at the top of a markdown file.

use anyhow::{Result, bail};

/// The front matter YAML, the body after it, and the 1-based line the body
/// starts on (for error messages that name lines in the whole file).
pub struct Split<'a> {
    pub yaml: &'a str,
    pub body: &'a str,
    pub body_line: usize,
}

pub fn split<'a>(text: &'a str, what: &str) -> Result<Split<'a>> {
    let Some(rest) = text.strip_prefix("---\n") else {
        bail!("{what}:1: expected YAML front matter starting with a `---` line");
    };
    let Some(end) = rest
        .find("\n---\n")
        .or_else(|| rest.strip_suffix("\n---").map(str::len))
    else {
        bail!("{what}:1: front matter is not closed by a `---` line");
    };
    let yaml = &rest[..end + 1];
    let body = rest.get(end + 5..).unwrap_or("");
    Ok(Split {
        yaml,
        body,
        body_line: yaml.lines().count() + 3,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let s = split("---\na: 1\nb: 2\n---\nbody\n", "f").unwrap();
        assert_eq!(s.yaml, "a: 1\nb: 2\n");
        assert_eq!(s.body, "body\n");
        assert_eq!(s.body_line, 5);
        assert!(split("no front matter", "f").is_err());
        assert!(split("---\na: 1\n", "f").is_err());
    }
}
