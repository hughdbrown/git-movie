//! Text to speech behind a small interface, with macOS `say` as the one
//! provider. Add a provider by implementing [`TtsProvider`] and naming it
//! in [`provider`].

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use git_movie_core::config::TtsConfig;

/// Sample rate of every clip a provider writes: 16-bit mono PCM WAV.
pub const SAMPLE_RATE: u32 = 22_050;

pub trait TtsProvider: Send + Sync {
    fn name(&self) -> &str;
    /// Everything that changes the audio for a given text and voice; part
    /// of the cache key.
    fn settings_key(&self) -> String;
    /// The voice used when a segment names none; empty for the system's.
    fn default_voice(&self) -> &str;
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
            voice: config.voice.clone(),
            rate: config.rate,
        }
    }

    /// The names of the installed voices.
    pub fn voices() -> Result<Vec<String>> {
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
}

impl TtsProvider for MacSay {
    fn name(&self) -> &str {
        "say"
    }

    fn settings_key(&self) -> String {
        format!("say|rate={}", self.rate)
    }

    fn default_voice(&self) -> &str {
        &self.voice
    }

    fn check(&self, voice: &str) -> Result<()> {
        let voices = Self::voices()?;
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

/// The provider named by `--tts`, else by `config.json`.
pub fn provider(config: &TtsConfig, flag: Option<&str>) -> Result<Box<dyn TtsProvider>> {
    match flag.unwrap_or(&config.provider) {
        "say" => Ok(Box::new(MacSay::new(config))),
        other => bail!("unknown TTS provider {other:?}; the providers are: say (macOS)"),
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
}
