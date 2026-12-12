//! `git-movie config`: ask about each setting a person is likely to
//! change, show what it can be set to, and write config.json (and the
//! selected model in llm.json).

use std::io::{BufRead, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use git_movie_core::config::{CONFIG_FILE, Config, LLM_FILE, TtsConfig};
use git_movie_core::{llm, parse_duration_s};

/// How the empty voice (the provider's own default) is shown and typed.
const DEFAULT_VOICE: &str = "default";

/// Ask one question. `choices` empty means free text. An empty answer, or
/// the end of the input, keeps `current`; a number picks from a numbered
/// list. Asks again until `valid` accepts the answer.
fn ask(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    question: &str,
    choices: &[String],
    current: &str,
    valid: &dyn Fn(&str) -> Result<()>,
) -> Result<String> {
    let numbered = !choices.is_empty() && choices.len() <= 20;
    if numbered {
        for (i, choice) in choices.iter().enumerate() {
            writeln!(out, "  {:>2}. {choice}", i + 1)?;
        }
    } else if !choices.is_empty() {
        writeln!(out, "  {}", choices.join(", "))?;
    }
    loop {
        write!(out, "{question} [{current}]: ")?;
        out.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            writeln!(out)?;
            return Ok(current.to_string());
        }
        let answer = match line.trim() {
            "" => return Ok(current.to_string()),
            answer => match answer.parse::<usize>() {
                Ok(n) if numbered && (1..=choices.len()).contains(&n) => choices[n - 1].as_str(),
                _ => answer,
            },
        };
        if !choices.is_empty() && !choices.iter().any(|c| c == answer) {
            writeln!(out, "  {answer:?} is not one of the choices.")?;
            continue;
        }
        match valid(answer) {
            Ok(()) => return Ok(answer.to_string()),
            Err(e) => writeln!(out, "  {e:#}")?,
        }
    }
}

/// `text` (llm.json) with its top-level `"model"` set to `name`, or None
/// when the file has no such line to change.
fn with_selected_model(text: &str, name: &str) -> Option<String> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("\"model\""))?;
    let colon = line.find(':')?;
    let open = colon + line[colon..].find('"')?;
    let close = open + 1 + line[open + 1..].find('"')?;
    let changed = format!("{}\"{name}\"{}", &line[..open], &line[close + 1..]);
    Some(text.replacen(line, &changed, 1))
}

fn choose_model(home: &Path, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<()> {
    let path = home.join(LLM_FILE);
    writeln!(
        out,
        "\nModel: writes the story, the storyboard and the narration."
    )?;
    let file = match llm::load_models(home) {
        Ok(file) if !file.models.is_empty() => file,
        Ok(_) => {
            writeln!(out, "  {} lists no models; add one there.", path.display())?;
            return Ok(());
        }
        Err(e) => {
            writeln!(out, "  Skipped: {e:#}")?;
            return Ok(());
        }
    };
    let names: Vec<String> = file.models.iter().map(|m| m.full_name()).collect();
    let current = file.selected.clone().unwrap_or_default();
    let chosen = ask(input, out, "Model", &names, &current, &|_| Ok(()))?;
    if chosen == current || chosen.is_empty() {
        return Ok(());
    }
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let Some(changed) = with_selected_model(&text, &chosen) else {
        writeln!(
            out,
            "  {} has no \"model\" line to change; add \"model\": \"{chosen}\" at its top level.",
            path.display()
        )?;
        return Ok(());
    };
    std::fs::write(&path, &changed).with_context(|| format!("writing {}", path.display()))?;
    // The line was found by its text, not by parsing: check what it did.
    if llm::load_models(home).ok().and_then(|f| f.selected) != Some(chosen.clone()) {
        std::fs::write(&path, &text).with_context(|| format!("restoring {}", path.display()))?;
        bail!(
            "could not select {chosen} in {}; the file is unchanged. Set \"model\" there by hand",
            path.display()
        );
    }
    Ok(())
}

/// Walk through the settings and save them. `voices` lists the voices of
/// a provider (an error when the provider is not set up).
pub fn run(
    home: &Path,
    mut config: Config,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    voices: &dyn Fn(&TtsConfig, &str) -> Result<Vec<String>>,
) -> Result<()> {
    let path = home.join(CONFIG_FILE);
    writeln!(
        out,
        "Settings in {}. Press Enter to keep the value in [brackets].",
        path.display()
    )?;

    writeln!(out, "\nNarration technology:")?;
    writeln!(
        out,
        "  say     macOS speech. Nothing to install; sounds synthetic unless"
    )?;
    writeln!(
        out,
        "          you download an Enhanced or Premium voice in System Settings."
    )?;
    writeln!(
        out,
        "  kokoro  a neural voice that runs on this machine. Sounds natural;"
    )?;
    writeln!(
        out,
        "          needs Node.js and a one-time install (see the README, Voices)."
    )?;
    let providers = ["say".to_string(), "kokoro".to_string()];
    let provider = ask(
        input,
        out,
        "Technology",
        &providers,
        &config.tts.provider,
        &|_| Ok(()),
    )?;
    if provider != config.tts.provider {
        // The old voice belongs to the old provider.
        config.tts.voice = String::new();
        config.tts.provider = provider;
    }

    writeln!(out, "\nVoice of the narration ({}):", config.tts.provider)?;
    let mut names = match voices(&config.tts, &config.tts.provider) {
        Ok(names) => names,
        Err(e) => {
            writeln!(out, "  The voices cannot be listed: {e:#}")?;
            writeln!(
                out,
                "  Type a voice name, or keep the default and run `git-movie doctor`."
            )?;
            Vec::new()
        }
    };
    if !names.is_empty() {
        names.insert(0, DEFAULT_VOICE.to_string());
    }
    let current = match config.tts.voice.as_str() {
        "" => DEFAULT_VOICE,
        voice => voice,
    };
    let voice = ask(input, out, "Voice", &names, current, &|_| Ok(()))?;
    config.tts.voice = Some(voice)
        .filter(|v| v != DEFAULT_VOICE)
        .unwrap_or_default();

    if config.tts.provider == "say" {
        writeln!(
            out,
            "\nSpeaking rate in words per minute (150 is slow, 200 is fast)."
        )?;
        config.tts.rate = ask(
            input,
            out,
            "Rate",
            &[],
            &config.tts.rate.to_string(),
            &|a| match a.parse::<u32>() {
                Ok(80..=400) => Ok(()),
                _ => bail!("a number from 80 to 400"),
            },
        )?
        .parse()?;
    }

    writeln!(
        out,
        "\nLength of a film when --target-length is not given, e.g. 5m, 90s, 2m30s."
    )?;
    config.target_length = ask(input, out, "Length", &[], &config.target_length, &|a| {
        parse_duration_s(a).map(|_| ())
    })?;

    choose_model(home, input, out)?;

    std::fs::create_dir_all(home).with_context(|| format!("creating {}", home.display()))?;
    std::fs::write(&path, config.render())
        .with_context(|| format!("writing {}", path.display()))?;
    writeln!(out, "\nWrote {}.", path.display())?;
    writeln!(
        out,
        "It also holds pacing and limits (wpm, lead_s, tail_s, max_tokens, max_commits), each with a comment."
    )?;
    writeln!(out, "Check the result with `git-movie doctor`.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use git_movie_core::config::STARTER_LLM;

    fn fake_voices(_: &TtsConfig, provider: &str) -> Result<Vec<String>> {
        match provider {
            "kokoro" => Ok(vec!["af_heart".into(), "bm_george".into()]),
            _ => bail!("say is not here"),
        }
    }

    fn walk(home: &Path, answers: &str) -> String {
        let mut out = Vec::new();
        let config = Config::load(home).unwrap();
        run(
            home,
            config,
            &mut answers.as_bytes(),
            &mut out,
            &fake_voices,
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn answers_are_saved_and_enter_keeps_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(LLM_FILE), STARTER_LLM).unwrap();
        // kokoro; voice 3 of (default, af_heart, bm_george); a bad length,
        // then a good one; model by name.
        let shown = walk(tmp.path(), "kokoro\n3\nlong\n8m\nollama/qwen3:latest\n");
        assert!(shown.contains("2. af_heart"), "{shown}");
        assert!(!shown.contains("Rate"), "kokoro has no rate: {shown}");
        let config = Config::load(tmp.path()).unwrap();
        assert_eq!(config.tts.provider, "kokoro");
        assert_eq!(config.tts.voice, "bm_george");
        assert_eq!(config.target_length, "8m");
        assert_eq!(config.wpm, Config::default().wpm);
        let models = llm::load_models(tmp.path()).unwrap();
        assert_eq!(models.selected.as_deref(), Some("ollama/qwen3:latest"));
        // The comments and the other providers in llm.json are untouched.
        let llm_text = std::fs::read_to_string(tmp.path().join(LLM_FILE)).unwrap();
        assert_eq!(
            llm_text,
            STARTER_LLM.replace("claude-code/claude-sonnet-5", "ollama/qwen3:latest")
        );

        // No answers at all: nothing changes.
        walk(tmp.path(), "");
        assert_eq!(Config::load(tmp.path()).unwrap(), config);

        // Back to say: the kokoro voice is dropped, the voices cannot be
        // listed so a name is typed, and the rate is asked.
        walk(tmp.path(), "say\nDaniel\n190\n");
        let config = Config::load(tmp.path()).unwrap();
        assert_eq!(
            (config.tts.provider.as_str(), config.tts.voice.as_str()),
            ("say", "Daniel")
        );
        assert_eq!(config.tts.rate, 190);
        assert_eq!(config.target_length, "8m");
    }

    #[test]
    fn a_wrong_choice_is_asked_again() {
        let tmp = tempfile::tempdir().unwrap();
        let shown = walk(tmp.path(), "espeak\nkokoro\n9\naf_heart\n");
        assert!(
            shown.contains("\"espeak\" is not one of the choices"),
            "{shown}"
        );
        assert!(shown.contains("\"9\" is not one of the choices"), "{shown}");
        assert!(
            shown.contains("Skipped: no models are configured"),
            "{shown}"
        );
        assert_eq!(Config::load(tmp.path()).unwrap().tts.voice, "af_heart");
    }
}
