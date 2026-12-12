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
}

/// A commented starter `config.json`.
pub const STARTER_CONFIG: &str = r#"// git-movie settings. The models are in llm.json, beside this file.
{
  "tts": {
    "provider": "say",      // "say" (macOS) or "kokoro" (local neural voice)
    "voice": "",            // "" is the provider's default; else a name from
                            // say -v '?'  or  npx hyperframes tts --list
    "rate": 175             // words per minute (say only)
  },
  "wpm": 150,               // used to estimate narration length
  "lead_s": 0.4,            // silence before each scene's narration
  "tail_s": 0.8,            // silence after it
  "max_tokens": 16000,      // cap on reply tokens per LLM call
  "max_commits": 20000      // histories longer than this are sampled
}
"#;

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
    fn starter_config_parses_to_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(CONFIG_FILE), STARTER_CONFIG).unwrap();
        assert_eq!(Config::load(tmp.path()).unwrap(), Config::default());
    }

    #[test]
    fn unknown_key_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(CONFIG_FILE), r#"{"wpn": 3}"#).unwrap();
        let err = format!("{:#}", Config::load(tmp.path()).unwrap_err());
        assert!(err.contains("wpn"), "{err}");
    }
}
