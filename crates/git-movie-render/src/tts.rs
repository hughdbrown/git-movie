//! Text to speech behind a small interface. The providers are macOS `say`
//! and Kokoro (a local neural voice, run through `npx hyperframes tts`).
//! Add a provider by implementing [`TtsProvider`] and naming it in
//! [`provider`].

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use git_movie_core::config::{TtsConfig, home_dir};

/// Sample rate of every clip a provider writes: 16-bit mono PCM WAV.
pub const SAMPLE_RATE: u32 = 22_050;

pub trait TtsProvider: Send + Sync {
    fn name(&self) -> &str;
    /// Everything that changes the audio for a given text and voice; part
    /// of the cache key.
    fn settings_key(&self) -> String;
    /// The voice used when a segment names none; empty for the system's.
    fn default_voice(&self) -> &str;
    /// The voices that can be named, for `git-movie config` to offer.
    fn voices(&self) -> Result<Vec<String>>;
    /// Fail with a message the user can act on when the provider cannot
    /// run (program missing, voice not installed).
    fn check(&self, voice: &str) -> Result<()>;
    /// Write `text` spoken by `voice` to `out` as 16-bit mono WAV at
    /// [`SAMPLE_RATE`].
    fn synthesize(&self, text: &str, voice: &str, out: &Path) -> Result<()>;
}

/// macOS `say`: offline, installed with the system.
pub struct MacSay {
    voice: String,
    rate: u32,
}

impl MacSay {
    pub fn new(config: &TtsConfig) -> Self {
        Self {
            voice: configured_voice(config, "say", ""),
            rate: config.rate,
        }
    }
}

impl TtsProvider for MacSay {
    fn name(&self) -> &str {
        "say"
    }

    fn voices(&self) -> Result<Vec<String>> {
        let output = Command::new("say")
            .args(["-v", "?"])
            .output()
            .context("running `say` (text to speech needs macOS; use --no-audio elsewhere)")?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            // "Samantha            en_US    # Hello..." Names may hold spaces.
            .filter_map(|line| {
                let name = line.split('#').next()?.trim_end();
                let (name, _locale) = name.rsplit_once(char::is_whitespace)?;
                Some(name.trim().to_string())
            })
            .collect())
    }

    fn settings_key(&self) -> String {
        format!("say|rate={}", self.rate)
    }

    fn default_voice(&self) -> &str {
        &self.voice
    }

    fn check(&self, voice: &str) -> Result<()> {
        let voices = self.voices()?;
        // An empty voice is the system's default, which always exists.
        if !voice.is_empty() && !voices.iter().any(|v| v == voice) {
            bail!(
                "the voice {voice:?} is not installed. List voices with `say -v '?'`, and set \"tts\": {{\"voice\": ...}} in config.json or the voice of the segment in script.md"
            );
        }
        Ok(())
    }

    fn synthesize(&self, text: &str, voice: &str, out: &Path) -> Result<()> {
        // The text goes through a file: as an argument, text starting with
        // a dash would be read as an option.
        let input = out.with_extension("txt");
        std::fs::write(&input, text).with_context(|| format!("writing {}", input.display()))?;
        let output = Command::new("say")
            .args(if voice.is_empty() {
                vec![]
            } else {
                vec!["-v", voice]
            })
            .args(["-r", &self.rate.to_string()])
            .args([
                "--file-format=WAVE",
                &format!("--data-format=LEI16@{SAMPLE_RATE}"),
            ])
            .arg("-o")
            .arg(out)
            .arg("-f")
            .arg(&input)
            .output()
            .context("running `say`")?;
        let _ = std::fs::remove_file(&input);
        if !output.status.success() {
            bail!(
                "say failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(())
    }
}

/// config.json's voice belongs to config.json's provider: another
/// provider would not know it, and gets `fallback`.
fn configured_voice(config: &TtsConfig, provider: &str, fallback: &str) -> String {
    if config.provider == provider && !config.voice.is_empty() {
        config.voice.clone()
    } else {
        fallback.to_string()
    }
}

/// Kokoro, a neural voice that runs on this machine, through the
/// HyperFrames CLI: `npx hyperframes tts`. Needs Node's `npx` and a Python
/// with `kokoro-onnx` and `soundfile`.
// shortcut: one npx start (seconds) per uncached piece of narration; call
// kokoro-onnx from one long-lived process if first renders get too slow.
pub struct Kokoro {
    voice: String,
    python: Option<PathBuf>,
}

impl Kokoro {
    pub const DEFAULT_VOICE: &str = "af_heart";

    pub fn new(config: &TtsConfig) -> Self {
        // kokoro-onnx often has no build for the newest system Python, so
        // a virtual environment beside config.json is used when it exists.
        let python = home_dir()
            .ok()
            .map(|home| home.join("kokoro/bin/python"))
            .filter(|python| python.exists());
        Self {
            voice: configured_voice(config, "kokoro", Self::DEFAULT_VOICE),
            python,
        }
    }

    fn hyperframes(&self) -> Command {
        let mut command = Command::new("npx");
        command.args(["--yes", "hyperframes", "tts"]);
        if let Some(python) = &self.python
            && std::env::var_os("HYPERFRAMES_PYTHON").is_none()
        {
            command.env("HYPERFRAMES_PYTHON", python);
        }
        command
    }
}

impl TtsProvider for Kokoro {
    fn name(&self) -> &str {
        "kokoro"
    }

    fn settings_key(&self) -> String {
        "kokoro".to_string()
    }

    fn default_voice(&self) -> &str {
        &self.voice
    }

    fn voices(&self) -> Result<Vec<String>> {
        let list = self
            .hyperframes()
            .args(["--list", "--json"])
            .output()
            .context("running `npx hyperframes tts` (the kokoro voice needs Node.js: `brew install node`)")?;
        if !list.status.success() {
            bail!(
                "`npx hyperframes tts --list` failed: {}",
                String::from_utf8_lossy(&list.stderr).trim()
            );
        }
        let voices: Vec<serde_json::Value> = serde_json::from_slice(&list.stdout)
            .context("reading the voices from `npx hyperframes tts --list --json`")?;
        Ok(voices
            .iter()
            .filter_map(|voice| voice["id"].as_str().map(str::to_string))
            .collect())
    }

    fn check(&self, voice: &str) -> Result<()> {
        if !self.voices()?.iter().any(|v| v == voice) {
            bail!(
                "kokoro has no voice {voice:?}. List voices with `npx hyperframes tts --list`, and set `voice:` at the top of script.md or \"tts\": {{\"voice\": ...}} in config.json"
            );
        }
        let python = std::env::var_os("HYPERFRAMES_PYTHON")
            .map(PathBuf::from)
            .or_else(|| self.python.clone())
            .unwrap_or_else(|| PathBuf::from("python3"));
        let imports = Command::new(&python)
            .args(["-c", "import kokoro_onnx, soundfile"])
            .output();
        if !imports.is_ok_and(|output| output.status.success()) {
            let home = home_dir()?.join("kokoro");
            bail!(
                "{} cannot import kokoro_onnx and soundfile. Install them with: uv venv --python 3.12 {home} && uv pip install --python {home}/bin/python kokoro-onnx soundfile",
                python.display(),
                home = home.display()
            );
        }
        Ok(())
    }

    fn synthesize(&self, text: &str, voice: &str, out: &Path) -> Result<()> {
        let input = out.with_extension("txt");
        // Kokoro speaks at 24 kHz; ffmpeg brings it to SAMPLE_RATE.
        let raw = out.with_extension("raw.wav");
        std::fs::write(&input, text).with_context(|| format!("writing {}", input.display()))?;
        let spoken = self
            .hyperframes()
            .arg("--text-file")
            .arg(&input)
            .args(["--voice", voice])
            .arg("--output")
            .arg(&raw)
            .output()
            .context("running `npx hyperframes tts`");
        let _ = std::fs::remove_file(&input);
        let spoken = spoken?;
        if !spoken.status.success() || !raw.exists() {
            bail!(
                "npx hyperframes tts failed: {}",
                String::from_utf8_lossy(&spoken.stderr).trim()
            );
        }
        let converted = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-i"])
            .arg(&raw)
            .args(["-ar", &SAMPLE_RATE.to_string(), "-ac", "1"])
            .args(["-c:a", "pcm_s16le", "-f", "wav"])
            .arg(out)
            .output()
            .context("running ffmpeg");
        let _ = std::fs::remove_file(&raw);
        let converted = converted?;
        if !converted.status.success() {
            bail!(
                "ffmpeg could not convert the speech: {}",
                String::from_utf8_lossy(&converted.stderr).trim()
            );
        }
        Ok(())
    }
}

/// The provider named by `name` (`--tts`, or `tts:` in script.md), else by
/// `config.json`.
pub fn provider(config: &TtsConfig, name: Option<&str>) -> Result<Box<dyn TtsProvider>> {
    match name.unwrap_or(&config.provider) {
        "say" => Ok(Box::new(MacSay::new(config))),
        "kokoro" => Ok(Box::new(Kokoro::new(config))),
        other => bail!(
            "unknown TTS provider {other:?}; the providers are: say (macOS), kokoro (local neural voice)"
        ),
    }
}

/// Read a provider's WAV as mono samples.
pub fn read_wav(path: &Path) -> Result<Vec<i16>> {
    let mut reader =
        hound::WavReader::open(path).with_context(|| format!("reading {}", path.display()))?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_rate != SAMPLE_RATE || spec.bits_per_sample != 16 {
        bail!(
            "{}: expected 16-bit mono at {SAMPLE_RATE} Hz, found {}-bit, {} channel(s), {} Hz",
            path.display(),
            spec.bits_per_sample,
            spec.channels,
            spec.sample_rate
        );
    }
    reader
        .samples::<i16>()
        .collect::<std::result::Result<Vec<i16>, _>>()
        .with_context(|| format!("decoding {}", path.display()))
}

pub fn write_wav(path: &Path, samples: &[i16]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .with_context(|| format!("writing {}", path.display()))?;
    for &sample in samples {
        writer.write_sample(sample)?;
    }
    writer
        .finalize()
        .with_context(|| format!("finishing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_and_format_check() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.wav");
        let samples: Vec<i16> = (0..1000).map(|i| (i * 13 % 2000 - 1000) as i16).collect();
        write_wav(&path, &samples).unwrap();
        assert_eq!(read_wav(&path).unwrap(), samples);

        let stereo = tmp.path().join("b.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        hound::WavWriter::create(&stereo, spec)
            .unwrap()
            .finalize()
            .unwrap();
        let err = read_wav(&stereo).unwrap_err().to_string();
        assert!(err.contains("expected 16-bit mono"), "{err}");
    }

    #[test]
    fn unknown_provider_is_refused() {
        let err = provider(&TtsConfig::default(), Some("espeak"))
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("say"), "{err}");
        assert_eq!(provider(&TtsConfig::default(), None).unwrap().name(), "say");
    }

    #[test]
    fn a_voice_configured_for_one_provider_is_not_given_to_another() {
        let config = TtsConfig {
            voice: "Daniel".into(),
            ..TtsConfig::default()
        };
        assert_eq!(provider(&config, None).unwrap().default_voice(), "Daniel");
        let kokoro = provider(&config, Some("kokoro")).unwrap();
        assert_eq!(kokoro.default_voice(), Kokoro::DEFAULT_VOICE);
        let config = TtsConfig {
            provider: "kokoro".into(),
            voice: "bm_george".into(),
            ..TtsConfig::default()
        };
        assert_eq!(
            provider(&config, None).unwrap().default_voice(),
            "bm_george"
        );
        assert_eq!(provider(&config, Some("say")).unwrap().default_voice(), "");
    }
}
