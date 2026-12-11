//! ffmpeg: encode raw frames to H.264 clips, and join clips and audio
//! into the final MP4.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

/// Encoder settings; part of the clip cache key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// Fast and small, for `--preview`.
    Preview,
    Full,
}

impl Quality {
    fn args(self) -> [&'static str; 4] {
        match self {
            Quality::Preview => ["-preset", "veryfast", "-crf", "28"],
            Quality::Full => ["-preset", "medium", "-crf", "18"],
        }
    }
}

/// Check that ffmpeg runs and can encode H.264 and AAC. Returns its
/// version line.
pub fn check() -> Result<String> {
    let missing = "ffmpeg was not found on PATH. Install it (macOS: `brew install ffmpeg`) and run `git-movie doctor`";
    let version = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map_err(|_| anyhow!(missing))?;
    let encoders = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .map_err(|_| anyhow!(missing))?;
    let list = String::from_utf8_lossy(&encoders.stdout);
    if !list.contains("libx264") {
        bail!(
            "this ffmpeg build has no libx264 encoder; install a full build (macOS: `brew install ffmpeg`)"
        );
    }
    if !list
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some("aac"))
    {
        bail!(
            "this ffmpeg build has no aac encoder; install a full build (macOS: `brew install ffmpeg`)"
        );
    }
    Ok(String::from_utf8_lossy(&version.stdout)
        .lines()
        .next()
        .unwrap_or("ffmpeg")
        .to_string())
}

/// A running ffmpeg that turns RGBA frames on stdin into a video-only MP4.
pub struct Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
    out: PathBuf,
    partial: PathBuf,
}

impl Encoder {
    pub fn start(
        out: &Path,
        width: u32,
        height: u32,
        fps: u32,
        quality: Quality,
    ) -> Result<Encoder> {
        // Encode beside the target and rename when done, so a killed run
        // never leaves a truncated clip in the cache.
        let partial = out.with_extension("partial.mp4");
        let mut child = Command::new("ffmpeg")
            .args(["-y", "-hide_banner", "-loglevel", "error"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
            .args([
                "-s",
                &format!("{width}x{height}"),
                "-r",
                &fps.to_string(),
                "-i",
                "-",
            ])
            .args(["-an", "-c:v", "libx264"])
            .args(quality.args())
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(&partial)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("starting ffmpeg")?;
        let stdin = child.stdin.take();
        Ok(Encoder {
            child,
            stdin,
            out: out.to_path_buf(),
            partial,
        })
    }

    pub fn write(&mut self, frame: &[u8]) -> Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| anyhow!("the encoder is closed"))?;
        stdin
            .write_all(frame)
            .context("writing a frame to ffmpeg (it may have exited: see its error above)")
    }

    pub fn finish(mut self) -> Result<()> {
        drop(self.stdin.take());
        let output = self
            .child
            .wait_with_output()
            .context("waiting for ffmpeg")?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&self.partial);
            bail!(
                "ffmpeg failed encoding {}: {}",
                self.out.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        std::fs::rename(&self.partial, &self.out)
            .with_context(|| format!("moving the clip to {}", self.out.display()))
    }
}

/// Join `clips` (same size, rate and codec) and optional audio into `out`.
/// The video is copied, not re-encoded.
pub fn assemble(clips: &[PathBuf], audio: Option<&Path>, out: &Path, scratch: &Path) -> Result<()> {
    let list = scratch.join("concat.txt");
    let mut text = String::new();
    for clip in clips {
        let path = std::path::absolute(clip)?;
        text.push_str(&format!(
            "file '{}'\n",
            path.display().to_string().replace('\'', "'\\''")
        ));
    }
    std::fs::write(&list, text).with_context(|| format!("writing {}", list.display()))?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut command = Command::new("ffmpeg");
    command
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "concat", "-safe", "0", "-i"])
        .arg(&list);
    if let Some(audio) = audio {
        command
            .arg("-i")
            .arg(audio)
            .args(["-c:a", "aac", "-b:a", "160k"]);
    }
    command
        .args(["-c:v", "copy", "-movflags", "+faststart"])
        .arg(out);
    let output = command.output().context("running ffmpeg")?;
    if !output.status.success() {
        bail!(
            "ffmpeg failed assembling {}: {}",
            out.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}
