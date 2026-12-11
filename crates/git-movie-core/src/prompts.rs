//! Prompt templates: versioned files, not strings in code.
//!
//! A template is markdown with front matter (`name`, `version`) and two
//! sections, `## system` and `## user`, with `{{name}}` placeholders. The
//! defaults are embedded; a file of the same name in
//! `$GIT_MOVIE_HOME/prompts/` replaces one.

use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use serde::Deserialize;

use crate::frontmatter;

const EMBEDDED: &[(&str, &str)] = &[
    ("storyarc-map", include_str!("../prompts/storyarc-map.md")),
    (
        "storyarc-algorithms",
        include_str!("../prompts/storyarc-algorithms.md"),
    ),
    (
        "storyarc-reduce",
        include_str!("../prompts/storyarc-reduce.md"),
    ),
    ("storyboard", include_str!("../prompts/storyboard.md")),
    ("script-scene", include_str!("../prompts/script-scene.md")),
];

static PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{([a-z_]+)\}\}").expect("static regex"));

#[derive(Deserialize)]
struct Front {
    name: String,
    version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: String,
    pub version: u32,
    system: String,
    user: String,
}

/// The names of the built-in templates.
pub fn names() -> Vec<&'static str> {
    EMBEDDED.iter().map(|(name, _)| *name).collect()
}

/// The default text of a built-in template.
pub fn embedded(name: &str) -> Option<&'static str> {
    EMBEDDED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| *text)
}

impl Template {
    pub fn parse(text: &str, what: &str) -> Result<Template> {
        let split = frontmatter::split(text, what)?;
        let front: Front = serde_yaml_ng::from_str(split.yaml)
            .with_context(|| format!("{what}: front matter needs `name` and `version`"))?;
        let body = split.body;
        let (Some(system_at), Some(user_at)) = (body.find("## system\n"), body.find("## user\n"))
        else {
            bail!("{what}: expected a `## system` section followed by a `## user` section");
        };
        if user_at < system_at {
            bail!("{what}: `## system` must come before `## user`");
        }
        Ok(Template {
            name: front.name,
            version: front.version,
            system: body[system_at + "## system\n".len()..user_at]
                .trim()
                .to_string(),
            user: body[user_at + "## user\n".len()..].trim().to_string(),
        })
    }

    /// Load `name`: the override in `home/prompts/` if there is one, else
    /// the embedded default.
    pub fn load(name: &str, home: &Path) -> Result<Template> {
        let path = home.join("prompts").join(format!("{name}.md"));
        if path.exists() {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            return Template::parse(&text, &path.display().to_string());
        }
        let text = embedded(name).ok_or_else(|| anyhow!("no prompt template named {name:?}"))?;
        Template::parse(text, name)
    }

    /// `name@version`, for cache keys.
    pub fn id(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }

    /// The system and user prompts with every placeholder filled. A
    /// placeholder with no value is an error: a typo in a tuned template
    /// must not silently send `{{nmae}}` to the model.
    pub fn render(&self, vars: &[(&str, &str)]) -> Result<(String, String)> {
        let fill = |text: &str| -> Result<String> {
            let mut missing = None;
            let out = PLACEHOLDER.replace_all(text, |caps: &regex::Captures| {
                match vars.iter().find(|(name, _)| *name == &caps[1]) {
                    Some((_, value)) => value.to_string(),
                    None => {
                        missing = Some(caps[1].to_string());
                        String::new()
                    }
                }
            });
            match missing {
                Some(name) => bail!(
                    "prompt {}: no value for placeholder {{{{{name}}}}}",
                    self.name
                ),
                None => Ok(out.into_owned()),
            }
        };
        Ok((fill(&self.system)?, fill(&self.user)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_template_parses() {
        let home = tempfile::tempdir().unwrap();
        for name in names() {
            let template = Template::load(name, home.path()).unwrap();
            assert_eq!(template.name, name);
            assert!(template.version >= 1);
            assert!(
                !template.system.is_empty() && !template.user.is_empty(),
                "{name}"
            );
        }
    }

    #[test]
    fn renders_and_rejects_missing_values() {
        let t = Template::parse("---\nname: x\nversion: 3\n---\n## system\nBe {{tone}}.\n## user\nSay {{word}} {{word}}.\n", "x").unwrap();
        assert_eq!(t.id(), "x@3");
        let (system, user) = t
            .render(&[("tone", "kind"), ("word", "hi {{tone}}")])
            .unwrap();
        assert_eq!(system, "Be kind.");
        // Values are not expanded again.
        assert_eq!(user, "Say hi {{tone}} hi {{tone}}.");
        assert!(
            t.render(&[("tone", "kind")])
                .unwrap_err()
                .to_string()
                .contains("word")
        );
    }

    #[test]
    fn override_file_wins() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("prompts")).unwrap();
        std::fs::write(
            home.path().join("prompts/storyboard.md"),
            "---\nname: storyboard\nversion: 99\n---\n## system\nmine\n## user\nmine too\n",
        )
        .unwrap();
        assert_eq!(
            Template::load("storyboard", home.path()).unwrap().version,
            99
        );
    }
}
