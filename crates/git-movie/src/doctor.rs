//! `git-movie doctor`: check everything the stages need, one line each.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};
use git_movie_core::config::{CONFIG_FILE, Config, LLM_FILE, STARTER_CONFIG, STARTER_LLM};
use git_movie_core::llm::{self, Request};
use git_movie_render::{ffmpeg, tts};
use serde_json::json;

fn report(ok: bool, what: &str, detail: &str) -> bool {
    println!("{} {what}: {detail}", if ok { "ok  " } else { "FAIL" });
    ok
}

fn write_starter(path: &Path, text: &str) -> Result<()> {
    if path.exists() {
        println!("kept {} (it already exists)", path.display());
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    // llm.json may come to hold an API key.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("setting permissions on {}", path.display()))?;
    }
    println!("wrote {}", path.display());
    Ok(())
}

/// Run every check. Returns whether all of them passed.
pub fn run(
    home: &Path,
    config: &Config,
    model_flag: Option<&str>,
    init: bool,
    probe: bool,
) -> Result<bool> {
    if init {
        write_starter(&home.join(CONFIG_FILE), STARTER_CONFIG)?;
        write_starter(&home.join(LLM_FILE), STARTER_LLM)?;
    }
    let mut all = true;

    all &= match Command::new("git").arg("--version").output() {
        Ok(output) if output.status.success() => {
            report(true, "git", String::from_utf8_lossy(&output.stdout).trim())
        }
        _ => report(false, "git", "not found on PATH; every stage needs it"),
    };
    all &= match ffmpeg::check() {
        Ok(version) => report(true, "ffmpeg", &format!("{version} (libx264, aac)")),
        Err(e) => report(false, "ffmpeg", &format!("{e}. `film` needs it")),
    };
    // Every provider is checked, because a script.md can name any of
    // them; only the one config.json selects has to work.
    for name in ["say", "kokoro"] {
        let selected = name == config.tts.provider;
        let what = format!("text to speech ({name})");
        match tts::provider(&config.tts, Some(name))
            .and_then(|p| p.check(p.default_voice()).map(|()| p))
        {
            Ok(provider) => {
                report(
                    true,
                    &what,
                    &format!(
                        "{}{}{}",
                        match provider.default_voice() {
                            "" => "the system voice".to_string(),
                            voice => format!("voice {voice}"),
                        },
                        // Only `say` takes a rate.
                        match name {
                            "say" => format!(", {} words per minute", config.tts.rate),
                            _ => String::new(),
                        },
                        if selected {
                            ", selected in config.json"
                        } else {
                            ""
                        }
                    ),
                );
            }
            Err(e) if selected => {
                all &= report(
                    false,
                    &what,
                    &format!("{e:#}. `film --no-audio` works without it"),
                );
            }
            Err(e) => println!("  -  {what}: not set up (optional). {e:#}"),
        }
    }
    let config_path = home.join(CONFIG_FILE);
    report(
        true,
        "config",
        &if config_path.exists() {
            config_path.display().to_string()
        } else {
            format!("{} does not exist; using defaults", config_path.display())
        },
    );

    match llm::load_models(home) {
        Err(e) => all &= report(false, "models", &format!("{e:#}")),
        Ok(file) => {
            report(
                true,
                "models",
                &format!("{} in {}", file.models.len(), home.join(LLM_FILE).display()),
            );
            for model in &file.models {
                let usable = llm::backend_for(model);
                println!(
                    "       {:<44} {:<14} {}",
                    model.full_name(),
                    model.access.label(),
                    match &usable {
                        Ok(_) => "usable".to_string(),
                        Err(e) => format!("not usable: {e}"),
                    }
                );
            }
            match llm::select_model(&file, model_flag)
                .and_then(|model| Ok((model, llm::backend_for(model)?)))
            {
                Err(e) => all &= report(false, "selected model", &format!("{e:#}")),
                Ok((model, backend)) => {
                    report(
                        true,
                        "selected model",
                        &format!("{} ({})", model.full_name(), model.access.label()),
                    );
                    if probe {
                        let request = Request {
                            template: "doctor@1".to_string(),
                            label: "probe".to_string(),
                            system: "Reply with one JSON object and nothing else.".to_string(),
                            user: "Reply with {\"ok\": true}.".to_string(),
                            schema: json!({"type": "object", "required": ["ok"], "properties": {"ok": {"type": "boolean"}}}),
                            max_tokens: 200,
                        };
                        let started = std::time::Instant::now();
                        let outcome = backend
                            .complete(&request, &request.user)
                            .and_then(|reply| llm::extract_json(&reply.text));
                        all &= match outcome {
                            Ok(value) if value["ok"] == true => report(
                                true,
                                "probe",
                                &format!("answered in {:.1}s", started.elapsed().as_secs_f64()),
                            ),
                            Ok(value) => {
                                report(false, "probe", &format!("unexpected reply: {value}"))
                            }
                            Err(e) => report(false, "probe", &format!("{e:#}")),
                        };
                    }
                }
            }
        }
    }
    Ok(all)
}
