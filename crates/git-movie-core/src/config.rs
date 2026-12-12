//! `config.json`: git-movie's own settings (TTS, pacing, token caps). The
//! models live beside it in `llm.json` (see [`crate::llm`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

pub const CONFIG_FILE: &str = "config.json";
pub const LLM_FILE: &str = "llm.json";
pub const HOME_ENV: &str = "GIT_MOVIE_HOME";

/// The configuration directory: `$GIT_MOVIE_HOME`, else `~/.git-movie`.
pub fn home_dir() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    Ok(dirs::home_dir()
        .ok_or_else(|| anyhow!("cannot find the home directory; set {HOME_ENV}"))?
        .join(".git-movie"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TtsConfig {
    /// Which [`TtsProvider`](../../git_movie_render/tts) to use.
    pub provider: String,
    /// A voice of the provider. Empty means its default voice.
    pub voice: String,
    /// Speaking rate in words per minute, passed to `say -r`. Kokoro
    /// ignores it.
    pub rate: u32,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            provider: "say".to_string(),
            voice: String::new(),
            rate: 175,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub tts: TtsConfig,
    /// Words per minute used to estimate spoken duration.
    pub wpm: u32,
    /// Silence before narration starts in each scene, seconds.
    pub lead_s: f64,
    /// Silence after narration ends in each scene, seconds.
    pub tail_s: f64,
    /// Cap on reply tokens per LLM call, unless `llm.json` sets
    /// `body.max_tokens` for the model.
    pub max_tokens: u32,
    /// Above this many commits the history is sampled evenly.
    pub max_commits: usize,
    /// Length of a film when `--target-length` is not given, e.g. `5m`.
    pub target_length: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tts: TtsConfig::default(),
            wpm: 150,
            lead_s: 0.4,
            tail_s: 0.8,
            max_tokens: 16000,
            max_commits: 20000,
            target_length: "5m".to_string(),
        }
    }
}

/// JSON with `//` comments and trailing commas, as `opencode.json` allows.
pub fn parse_jsonc(text: &str, what: &str) -> Result<serde_json::Value> {
    let value: Option<serde_json::Value> =
        jsonc_parser::parse_to_serde_value(text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| anyhow!("{what}: {e}"))?;
    Ok(value.unwrap_or(serde_json::Value::Null))
}

impl Config {
    /// Load `config.json` from `home`; a missing file is the defaults.
    pub fn load(home: &Path) -> Result<Config> {
        let path = home.join(CONFIG_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        let what = path.display().to_string();
        let value = parse_jsonc(&text, &what)?;
        if value.is_null() {
            return Ok(Config::default());
        }
        serde_json::from_value(value).with_context(|| format!("{what}: invalid settings"))
    }

    /// The text of `config.json` for these settings, with a comment on
    /// every line. `git-movie config` and `doctor --init` write this.
    pub fn render(&self) -> String {
        let line = |indent: &str, key: &str, value: serde_json::Value, last: bool, note: &str| {
            let setting = format!("\"{key}\": {value}{}", if last { "" } else { "," });
            format!("{indent}{setting:<26} // {note}\n")
        };
        let tts = &self.tts;
        [
            "// git-movie settings. Change them with `git-movie config`, or here.\n".to_string(),
            "// The models are in llm.json, beside this file.\n{\n  \"tts\": {\n".to_string(),
            line(
                "    ",
                "provider",
                tts.provider.as_str().into(),
                false,
                "\"say\" (macOS) or \"kokoro\" (local neural voice)",
            ),
            line(
                "    ",
                "voice",
                tts.voice.as_str().into(),
                false,
                "\"\" is the provider's default; else a name from",
            ),
            format!(
                "    {:<26} // say -v '?'  or  npx hyperframes tts --list\n",
                ""
            ),
            line(
                "    ",
                "rate",
                tts.rate.into(),
                true,
                "words per minute (say only)",
            ),
            "  },\n".to_string(),
            line(
                "  ",
                "wpm",
                self.wpm.into(),
                false,
                "used to estimate narration length",
            ),
            line(
                "  ",
                "lead_s",
                self.lead_s.into(),
                false,
                "silence before each scene's narration",
            ),
            line(
                "  ",
                "tail_s",
                self.tail_s.into(),
                false,
                "silence after it",
            ),
            line(
                "  ",
                "max_tokens",
                self.max_tokens.into(),
                false,
                "cap on reply tokens per LLM call",
            ),
            line(
                "  ",
                "max_commits",
                self.max_commits.into(),
                false,
                "histories longer than this are sampled",
            ),
            line(
                "  ",
                "target_length",
                self.target_length.as_str().into(),
                true,
                "film length when --target-length is not given",
            ),
            "}\n".to_string(),
        ]
        .concat()
    }
}

/// A commented starter `config.json`.
/// A commented starter `llm.json`, in opencode's v2 format.
pub const STARTER_LLM: &str = r#"// The models git-movie can use, in opencode's config format (v2).
// A provider is a server or a subscription; each has models. Select one
// with "model" below, with --llm PROVIDER/MODEL, or with GIT_MOVIE_LLM.
{
  "$schema": "https://opencode.ai/config.json",
  "model": "claude-code/claude-sonnet-5",
  "providers": {
    // A Claude subscription, through the `claude` CLI.
    "claude-code": {
      "package": "claude-cli",
      "models": { "claude-sonnet-5": {}, "claude-opus-5-5": {} }
    },
    // Any OpenAI-compatible server: Ollama, LM Studio, vLLM, OpenRouter...
    "ollama": {
      "package": "aisdk:@ai-sdk/openai-compatible",
      "settings": { "baseURL": "http://localhost:11434/v1", "timeout": 600000 },
      "models": { "qwen3:latest": {} }
    }
    // A metered API needs its key variable named in "env":
    // "openai": {
    //   "package": "aisdk:@ai-sdk/openai",
    //   "env": ["OPENAI_API_KEY"],
    //   "models": { "gpt-5": {} }
    // }
  }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(tmp.path()).unwrap(), Config::default());
    }

    #[test]
    fn rendered_config_reads_back_the_same() {
        let tmp = tempfile::tempdir().unwrap();
        for config in [
            Config::default(),
            Config {
                tts: TtsConfig {
                    provider: "kokoro".into(),
                    voice: "a \"quoted\" name".into(),
                    rate: 200,
                },
                lead_s: 1.25,
                target_length: "2m30s".into(),
                ..Config::default()
            },
        ] {
            std::fs::write(tmp.path().join(CONFIG_FILE), config.render()).unwrap();
            assert_eq!(Config::load(tmp.path()).unwrap(), config);
        }
    }

    #[test]
    fn unknown_key_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(CONFIG_FILE), r#"{"wpn": 3}"#).unwrap();
        let err = format!("{:#}", Config::load(tmp.path()).unwrap_err());
        assert!(err.contains("wpn"), "{err}");
    }
}
