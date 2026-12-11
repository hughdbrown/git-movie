//! LLM access: model selection from `llm.json`, the two backends, and a
//! runner that caches replies, validates them against a JSON Schema, and
//! retries with the errors when a reply does not hold.
//!
//! `llm.json` is channel-atlas's file: opencode's v2 `model` + `providers`,
//! read with the same parser (`llm-config-files`). A provider is a server
//! or a subscription; each of its models is named `provider/model`.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use llm_config_files::{Access, ApiKey, LlmFile, Model};
use serde_json::{Value, json};

use crate::config::LLM_FILE;
use crate::workdir::Workdir;
use crate::{hash_parts, progress};

pub const LLM_ENV: &str = "GIT_MOVIE_LLM";
const DEFAULT_TIMEOUT_MS: u64 = 600_000;
/// Variables removed from `claude`'s environment: with a key set the CLI
/// bills the API account instead of using the subscription login.
const CLAUDE_ENV_REMOVED: [&str; 2] = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"];

/// One completion to request.
#[derive(Clone, Debug)]
pub struct Request {
    /// `name@version` of the prompt template; part of the cache key.
    pub template: String,
    /// Shown in progress lines, e.g. `map P2 1/3`.
    pub label: String,
    pub system: String,
    pub user: String,
    /// The JSON Schema the reply must satisfy.
    pub schema: Value,
    pub max_tokens: u32,
}

/// A model's reply, with the token counts the backend reported.
#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub text: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// The reply stopped at the token cap.
    pub truncated: bool,
}

/// The seam between git-movie and a model. Tests use a scripted fake.
pub trait Llm: Send + Sync {
    /// `provider/model`; part of the cache key.
    fn id(&self) -> &str;
    fn complete(&self, request: &Request, user: &str) -> Result<Reply>;
    /// How many requests to send at once. A local server usually runs one
    /// at a time and queues the rest, and the wait counts against each
    /// queued request's timeout.
    fn concurrency(&self) -> usize {
        4
    }
}

/// Rough token count: four characters per token.
pub fn estimate_tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(4)
}

/// The schema as it is sent to a model: without `$schema` and `$id`,
/// which some servers and the claude CLI try to resolve and then refuse.
fn wire_schema(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(object) = schema.as_object_mut() {
        object.remove("$schema");
        object.remove("$id");
    }
    schema
}

// ----- selection -----

/// Read `llm.json` from the config directory.
pub fn load_models(home: &Path) -> Result<LlmFile> {
    let path = home.join(LLM_FILE);
    if !path.exists() {
        bail!(
            "no models are configured: {} does not exist. Run `git-movie doctor --init` to write a starter file, then edit it",
            path.display()
        );
    }
    let file = LlmFile::read_file(&path).map_err(|e| anyhow!("{e}"))?;
    for warning in &file.warnings {
        progress::warn(format!("{}: {warning}", path.display()));
    }
    Ok(file)
}

/// The model named by `--llm`, else `$GIT_MOVIE_LLM`, else `model` in the
/// file. A bare provider name selects its model when it has exactly one.
pub fn select_model<'a>(file: &'a LlmFile, flag: Option<&str>) -> Result<&'a Model> {
    let env = std::env::var(LLM_ENV).ok().filter(|v| !v.is_empty());
    let Some(name) = flag.map(str::to_string).or(env).or(file.selected.clone()) else {
        bail!(
            "no model is selected: pass --llm PROVIDER/MODEL, set {LLM_ENV}, or set \"model\" in llm.json. Configured: {}",
            names(file)
        );
    };
    if let Some(model) = file.models.iter().find(|m| m.full_name() == name) {
        return Ok(model);
    }
    let of_provider: Vec<&Model> = file
        .models
        .iter()
        .filter(|m| m.provider.id == name)
        .collect();
    match of_provider.as_slice() {
        [one] => Ok(one),
        [] => bail!(
            "model {name:?} is not in llm.json. Configured: {}",
            names(file)
        ),
        many => bail!(
            "provider {name:?} has several models; name one: {}",
            many.iter()
                .map(|m| m.full_name())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn names(file: &LlmFile) -> String {
    if file.models.is_empty() {
        return "(none)".to_string();
    }
    file.models
        .iter()
        .map(Model::full_name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Package {
    OpenAiCompatible,
    OpenAi,
    ClaudeCli,
}

fn package_of(model: &Model) -> Result<Package> {
    let package = model.provider.package.as_deref().unwrap_or("").trim();
    Ok(match package.strip_prefix("aisdk:").unwrap_or(package) {
        "@ai-sdk/openai-compatible" | "@opencode/ai/providers/openai-compatible" => {
            Package::OpenAiCompatible
        }
        "@ai-sdk/openai"
        | "@opencode/ai/providers/openai"
        | "@opencode/ai/providers/openai/chat" => Package::OpenAi,
        "claude-cli" => Package::ClaudeCli,
        other => bail!(
            "{}: package {other:?} is not supported. Use aisdk:@ai-sdk/openai-compatible (with the vendor's OpenAI-compatible baseURL), aisdk:@ai-sdk/openai, or claude-cli",
            model.full_name()
        ),
    })
}

fn nested<'a>(model: &'a Model, section: &str, key: &str) -> Option<&'a Value> {
    let get = |map: &'a serde_json::Map<String, Value>| map.get(section).and_then(|s| s.get(key));
    get(&model.extra).or_else(|| get(&model.provider.extra))
}

fn resolve_key(model: &Model, package: Package) -> Result<Option<String>> {
    let from_env = |vars: &[String]| {
        vars.iter()
            .find_map(|v| std::env::var(v).ok().filter(|k| !k.is_empty()))
    };
    match model.access.api_key() {
        ApiKey::Literal(key) => Ok(Some(key.clone())),
        ApiKey::Env(vars) => match from_env(vars) {
            Some(key) => Ok(Some(key)),
            None => bail!(
                "{}: none of {} is set in the environment",
                model.full_name(),
                vars.join(", ")
            ),
        },
        // Only the vendor's own package falls back to the vendor's variable,
        // so a baseURL pointed elsewhere cannot be sent another host's key.
        ApiKey::None if package == Package::OpenAi => Ok(std::env::var("OPENAI_API_KEY").ok()),
        ApiKey::None => Ok(None),
    }
}

/// The provider's `body` with the model's on top: fields sent as they are
/// with every request (`max_tokens`, `reasoning_effort`, ...).
fn body_of(model: &Model) -> serde_json::Map<String, Value> {
    let mut body = serde_json::Map::new();
    for source in [&model.provider.extra, &model.extra] {
        if let Some(Value::Object(fields)) = source.get("body") {
            body.extend(fields.clone());
        }
    }
    body
}

/// Build the backend for a configured model.
pub fn backend_for(model: &Model) -> Result<Box<dyn Llm>> {
    let package = package_of(model)?;
    let id = model.full_name();
    let model_id = model.model_id.clone().unwrap_or_else(|| model.name.clone());
    if package == Package::ClaudeCli {
        return Ok(Box::new(ClaudeCli {
            id,
            program: model.access.base_url().unwrap_or("claude").to_string(),
            model: model_id,
        }));
    }
    let base_url = match (model.access.base_url(), package) {
        (Some(url), _) => url.trim_end_matches('/').to_string(),
        (None, Package::OpenAi) => "https://api.openai.com/v1".to_string(),
        (None, _) => bail!("{id}: settings.baseURL is required for an openai-compatible provider"),
    };
    let timeout = match nested(model, "settings", "timeout") {
        Some(Value::Bool(false)) => None,
        Some(value) => Some(Duration::from_millis(
            value.as_u64().unwrap_or(DEFAULT_TIMEOUT_MS),
        )),
        None => Some(Duration::from_millis(DEFAULT_TIMEOUT_MS)),
    };
    let local = matches!(model.access, Access::Local { .. });
    Ok(Box::new(HttpChat {
        id,
        url: format!("{base_url}/chat/completions"),
        key: resolve_key(model, package)?,
        model: model_id,
        timeout,
        body: body_of(model),
        local,
        dropped: Mutex::new(Vec::new()),
    }))
}

/// Load `llm.json`, select a model and build its backend.
pub fn connect(home: &Path, flag: Option<&str>) -> Result<Box<dyn Llm>> {
    let file = load_models(home)?;
    let model = select_model(&file, flag)?;
    progress::info(format!(
        "llm: {} ({})",
        model.full_name(),
        model.access.label()
    ));
    backend_for(model)
}

// ----- HTTP: OpenAI-compatible chat completions -----

struct HttpChat {
    id: String,
    url: String,
    key: Option<String>,
    model: String,
    timeout: Option<Duration>,
    /// `body` from llm.json (the provider's, overridden by the model's):
    /// sent with every request. Its `max_tokens` wins over the request's.
    body: serde_json::Map<String, Value>,
    local: bool,
    /// Optional body fields this server has rejected, so later calls skip
    /// them (`response_format`, `temperature`) or rename them (`max_tokens`).
    dropped: Mutex<Vec<&'static str>>,
}

impl HttpChat {
    fn body(&self, request: &Request, user: &str) -> Value {
        let dropped = self.dropped.lock().expect("dropped poisoned").clone();
        let mut body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": request.system},
                {"role": "user", "content": user},
            ],
            "stream": false,
        });
        let object = body.as_object_mut().expect("body is an object");
        if !dropped.contains(&"temperature") {
            object.insert("temperature".into(), json!(0));
        }
        if !dropped.contains(&"response_format") {
            object.insert(
                "response_format".into(),
                json!({"type": "json_schema", "json_schema": {"name": "reply", "schema": wire_schema(&request.schema)}}),
            );
        }
        let cap_name = if dropped.contains(&"max_tokens") {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        object.insert(cap_name.into(), json!(request.max_tokens));
        for (key, value) in &self.body {
            // The cap keeps whichever name this server accepts.
            let key = if key == "max_tokens" {
                cap_name
            } else {
                key.as_str()
            };
            object.insert(key.to_string(), value.clone());
        }
        body
    }
}

impl Llm for HttpChat {
    fn id(&self) -> &str {
        &self.id
    }

    fn concurrency(&self) -> usize {
        if self.local { 1 } else { 4 }
    }

    fn complete(&self, request: &Request, user: &str) -> Result<Reply> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(self.timeout)
            .http_status_as_error(false)
            .build()
            .into();
        // A server may reject an optional field; drop it and ask again.
        for _ in 0..4 {
            let mut post = agent
                .post(&self.url)
                .header("Content-Type", "application/json");
            if let Some(key) = &self.key {
                post = post.header("Authorization", &format!("Bearer {key}"));
            }
            let mut response = post.send_json(self.body(request, user)).map_err(|e| {
                let hint = match (e.to_string().contains("timeout"), self.local) {
                    (true, _) => " (raise settings.timeout for this provider in llm.json; it is in milliseconds)",
                    (false, true) => " (is the server running?)",
                    (false, false) => "",
                };
                anyhow!("POST {} failed: {e}{hint}", self.url)
            })?;
            let status = response.status().as_u16();
            let text = response
                .body_mut()
                .read_to_string()
                .with_context(|| format!("reading the reply from {}", self.url))?;
            if status == 400 {
                let lower = text.to_lowercase();
                let mut dropped = self.dropped.lock().expect("dropped poisoned");
                let rejected = ["max_tokens", "response_format", "temperature"]
                    .into_iter()
                    .find(|field| lower.contains(field) && !dropped.contains(field));
                if let Some(field) = rejected {
                    progress::verbose(format!(
                        "{}: server rejected {field}; retrying without it",
                        self.id
                    ));
                    dropped.push(field);
                    continue;
                }
            }
            if !(200..300).contains(&status) {
                bail!(
                    "{} returned HTTP {status}: {}",
                    self.url,
                    text.chars().take(600).collect::<String>()
                );
            }
            let value: Value = serde_json::from_str(&text)
                .with_context(|| format!("{} did not return JSON", self.url))?;
            let content = value["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| anyhow!("{} returned no message content", self.url))?;
            return Ok(Reply {
                text: content.to_string(),
                input_tokens: value["usage"]["prompt_tokens"].as_u64(),
                output_tokens: value["usage"]["completion_tokens"].as_u64(),
                truncated: value["choices"][0]["finish_reason"] == "length",
            });
        }
        bail!("{}: the server kept rejecting the request", self.url)
    }
}

// ----- the claude CLI, on a subscription -----

struct ClaudeCli {
    id: String,
    program: String,
    model: String,
}

impl Llm for ClaudeCli {
    fn id(&self) -> &str {
        &self.id
    }

    fn complete(&self, request: &Request, user: &str) -> Result<Reply> {
        let schema = serde_json::to_string(&wire_schema(&request.schema))?;
        let mut command = Command::new(&self.program);
        command
            .args(["-p", "--output-format", "json", "--model", &self.model])
            .args(["--append-system-prompt", &request.system])
            .args(["--json-schema", &schema])
            // No MCP servers, settings, hooks, skills or code-running tools:
            // the prompt carries text from a repository we do not control,
            // and the call's whole job is to read it and answer.
            .args([
                "--strict-mcp-config",
                "--restricted",
                "--disable-slash-commands",
            ])
            .arg("--no-session-persistence")
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in CLAUDE_ENV_REMOVED {
            command.env_remove(name);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("running {} (is the claude CLI installed?)", self.program))?;
        // Write stdin from a thread: a large prompt can fill the pipe while
        // the child is still writing its own output.
        let mut stdin = child.stdin.take().expect("stdin was piped");
        let prompt = user.to_string();
        let writer = std::thread::spawn(move || stdin.write_all(prompt.as_bytes()));
        let output = child.wait_with_output().context("waiting for claude")?;
        let _ = writer.join();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value: Value = serde_json::from_str(stdout.trim()).map_err(|_| {
            anyhow!(
                "claude exited {:?} without JSON: {} {}",
                output.status.code(),
                stdout.chars().take(300).collect::<String>(),
                String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(300)
                    .collect::<String>()
            )
        })?;
        if value["is_error"] == true {
            bail!(
                "claude reported an error: {}",
                value["result"].as_str().unwrap_or("(no message)")
            );
        }
        let text = match &value["structured_output"] {
            Value::Null => value["result"].as_str().unwrap_or_default().to_string(),
            structured => structured.to_string(),
        };
        let usage = &value["usage"];
        let input = [
            "input_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
        ]
        .iter()
        .filter_map(|k| usage[k].as_u64())
        .sum::<u64>();
        Ok(Reply {
            text,
            input_tokens: Some(input).filter(|n| *n > 0),
            output_tokens: usage["output_tokens"].as_u64(),
            truncated: value["stop_reason"] == "max_tokens",
        })
    }
}

// ----- runner: cache, validate, retry -----

/// Pull the JSON object out of a reply that may wrap it in prose or fences.
pub fn extract_json(text: &str) -> Result<Value> {
    let trimmed = text.trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Ok(value);
    }
    let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) else {
        bail!("the reply contains no JSON object");
    };
    serde_json::from_str(&trimmed[start..=end])
        .map_err(|e| anyhow!("the reply is not valid JSON: {e}"))
}

/// Schema violations of `value`, one line each, with the JSON path.
pub fn schema_errors(schema: &Value, value: &Value) -> Result<Vec<String>> {
    let validator =
        jsonschema::validator_for(schema).map_err(|e| anyhow!("invalid JSON Schema: {e}"))?;
    Ok(validator
        .iter_errors(value)
        .map(|e| {
            let path = e.instance_path().to_string();
            format!("{}: {e}", if path.is_empty() { "/" } else { &path })
        })
        .collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub calls: u64,
    pub cache_hits: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub retries: u64,
}

/// Runs requests against one model for one stage.
pub struct Runner<'a> {
    llm: &'a dyn Llm,
    workdir: &'a Workdir,
    retries: u32,
    usage: Mutex<Usage>,
    started: Instant,
    failed: AtomicBool,
    /// Ignore cached replies (they are still replaced): an explicit
    /// request to regenerate.
    refresh: bool,
}

impl<'a> Runner<'a> {
    pub fn new(llm: &'a dyn Llm, workdir: &'a Workdir) -> Self {
        Self {
            llm,
            workdir,
            retries: 2,
            usage: Mutex::new(Usage::default()),
            started: Instant::now(),
            failed: AtomicBool::new(false),
            refresh: false,
        }
    }

    /// Ask the model again even when a reply is cached.
    pub fn refreshing(mut self, refresh: bool) -> Self {
        self.refresh = refresh;
        self
    }

    pub fn model(&self) -> &str {
        self.llm.id()
    }

    fn key(&self, request: &Request) -> String {
        hash_parts([
            request.template.as_str(),
            self.llm.id(),
            &request.system,
            &request.user,
            &request.schema.to_string(),
        ])
    }

    pub fn is_cached(&self, request: &Request) -> bool {
        !self.refresh
            && self
                .workdir
                .cache_get::<Value>("llm", &self.key(request))
                .is_some()
    }

    /// Print what running `requests` would cost. `reply_tokens` is the
    /// expected reply size of one call.
    pub fn estimate(&self, stage: &str, requests: &[Request], reply_tokens: u64) {
        let fresh: Vec<&Request> = requests.iter().filter(|r| !self.is_cached(r)).collect();
        let input: u64 = fresh
            .iter()
            .map(|r| estimate_tokens(&r.system) + estimate_tokens(&r.user))
            .sum();
        let output = fresh.len() as u64 * reply_tokens;
        // A rough time: models read far faster than they write. A local
        // server is often slower than this, a hosted one faster.
        let seconds = input as f64 / 2000.0 + output as f64 / 60.0;
        progress::info(format!(
            "{stage}: {} LLM call(s), {} cached; estimate ~{input} input + ~{output} output tokens, roughly {} with {}",
            requests.len(),
            requests.len() - fresh.len(),
            human_duration(seconds),
            self.llm.id(),
        ));
    }

    /// Run one request. `check` returns the problems with a schema-valid
    /// reply (dangling refs, unknown ids); an empty list accepts it.
    pub fn call(
        &self,
        request: &Request,
        check: &(dyn Fn(&Value) -> Vec<String> + Sync),
    ) -> Result<Value> {
        let key = self.key(request);
        if let Some(hit) = self
            .workdir
            .cache_get::<Value>("llm", &key)
            .filter(|_| !self.refresh)
        {
            progress::verbose(format!("{}: cached", request.label));
            self.usage.lock().expect("usage poisoned").cache_hits += 1;
            return Ok(hit);
        }
        let mut user = request.user.clone();
        let mut problems: Vec<String> = Vec::new();
        for attempt in 0..=self.retries {
            if attempt > 0 {
                progress::info(format!(
                    "{}: reply rejected ({} problem(s)), retry {attempt}/{}",
                    request.label,
                    problems.len(),
                    self.retries
                ));
                for problem in problems.iter().take(5) {
                    progress::verbose(format!("- {problem}"));
                }
                user = format!(
                    "{}\n\n---\nYour previous reply was rejected for these reasons:\n{}\nReturn the complete corrected JSON. Use only commits, paths and line ranges that appear in the material above.",
                    request.user,
                    problems
                        .iter()
                        .take(20)
                        .map(|p| format!("- {p}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
            }
            let started = Instant::now();
            let reply = self
                .llm
                .complete(request, &user)
                .with_context(|| format!("LLM call {} failed", request.label))?;
            {
                let mut usage = self.usage.lock().expect("usage poisoned");
                usage.calls += 1;
                usage.retries += u64::from(attempt > 0);
                usage.input_tokens += reply
                    .input_tokens
                    .unwrap_or_else(|| estimate_tokens(&request.system) + estimate_tokens(&user));
                usage.output_tokens += reply
                    .output_tokens
                    .unwrap_or_else(|| estimate_tokens(&reply.text));
            }
            progress::verbose(format!(
                "{}: {:.1}s",
                request.label,
                started.elapsed().as_secs_f64()
            ));
            problems = match extract_json(&reply.text) {
                // Asking again would be cut off again, at the same cost.
                Err(_) if reply.truncated => {
                    self.failed.store(true, Ordering::Relaxed);
                    bail!(
                        "{}: the reply was cut off at the token cap before it was complete JSON. In llm.json, raise \"body\": {{\"max_tokens\": ...}} for {}, or, for a reasoning model, lower its reasoning (for example \"body\": {{\"reasoning_effort\": \"low\"}})",
                        request.label,
                        self.llm.id()
                    );
                }
                Err(e) => vec![e.to_string()],
                Ok(value) => {
                    let mut found = schema_errors(&request.schema, &value)?;
                    if found.is_empty() {
                        found = check(&value);
                    }
                    if found.is_empty() {
                        self.workdir.cache_put("llm", &key, &value)?;
                        return Ok(value);
                    }
                    found
                }
            };
        }
        self.failed.store(true, Ordering::Relaxed);
        bail!(
            "{}: the model's reply was still invalid after {} retries:\n{}",
            request.label,
            self.retries,
            problems
                .iter()
                .take(12)
                .map(|p| format!("  - {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }

    /// Run several independent requests, as many at a time as the model allows, keeping
    /// their order. The first failure is returned.
    pub fn call_all(
        &self,
        requests: &[Request],
        check: &(dyn Fn(usize, &Value) -> Vec<String> + Sync),
    ) -> Result<Vec<Value>> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results: Mutex<Vec<Option<Result<Value>>>> =
            Mutex::new((0..requests.len()).map(|_| None).collect());
        std::thread::scope(|scope| {
            for _ in 0..requests.len().min(self.llm.concurrency().max(1)) {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= requests.len() || self.failed.load(Ordering::Relaxed) {
                            break;
                        }
                        let result = self.call(&requests[i], &|value| check(i, value));
                        results.lock().expect("results poisoned")[i] = Some(result);
                    }
                });
            }
        });
        let mut out = Vec::with_capacity(requests.len());
        let mut skipped = false;
        for result in results.into_inner().expect("results poisoned") {
            match result {
                Some(Ok(value)) => out.push(value),
                Some(Err(e)) => return Err(e),
                None => skipped = true,
            }
        }
        if skipped {
            bail!("an LLM call failed");
        }
        Ok(out)
    }

    pub fn usage(&self) -> Usage {
        *self.usage.lock().expect("usage poisoned")
    }

    /// Print what the stage actually used.
    pub fn report(&self, stage: &str) {
        let usage = self.usage();
        progress::info(format!(
            "{stage}: {} LLM call(s) ({} retried), {} cached; {} input + {} output tokens; {}",
            usage.calls,
            usage.retries,
            usage.cache_hits,
            usage.input_tokens,
            usage.output_tokens,
            human_duration(self.started.elapsed().as_secs_f64()),
        ));
    }
}

pub fn human_duration(seconds: f64) -> String {
    if seconds < 90.0 {
        format!("{seconds:.0}s")
    } else {
        format!("{:.0}m{:02.0}s", (seconds / 60.0).floor(), seconds % 60.0)
    }
}

/// A scripted model for tests: each request is answered by `answer`.
pub struct FakeLlm<F: Fn(&Request, &str) -> String + Send + Sync> {
    pub answer: F,
    pub calls: std::sync::atomic::AtomicUsize,
}

impl<F: Fn(&Request, &str) -> String + Send + Sync> FakeLlm<F> {
    pub fn new(answer: F) -> Self {
        Self {
            answer,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub fn call_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl<F: Fn(&Request, &str) -> String + Send + Sync> Llm for FakeLlm<F> {
    fn id(&self) -> &str {
        "fake/model"
    }

    fn complete(&self, request: &Request, user: &str) -> Result<Reply> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(Reply {
            text: (self.answer)(request, user),
            ..Reply::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(user: &str) -> Request {
        Request {
            template: "t@1".into(),
            label: "test".into(),
            system: "sys".into(),
            user: user.into(),
            schema: json!({"type": "object", "required": ["n"], "properties": {"n": {"type": "integer"}}}),
            max_tokens: 100,
        }
    }

    const LLM_JSON: &str = r#"{
      // comments are allowed
      "model": "ollama/qwen3:latest",
      "providers": {
        "ollama": {
          "package": "aisdk:@ai-sdk/openai-compatible",
          "settings": { "baseURL": "http://localhost:11434/v1", "timeout": 1000 },
          "models": { "qwen3:latest": {}, "big": { "body": { "max_tokens": 4000 } } }
        },
        "claude-code": { "package": "claude-cli", "models": { "claude-sonnet-5": {} } },
        "native": { "package": "aisdk:@ai-sdk/anthropic", "models": { "m": {} } }
      }
    }"#;

    #[test]
    fn selects_models_by_name_provider_and_default() {
        let file = LlmFile::parse(LLM_JSON).unwrap();
        assert_eq!(
            select_model(&file, None).unwrap().full_name(),
            "ollama/qwen3:latest"
        );
        assert_eq!(select_model(&file, Some("ollama/big")).unwrap().name, "big");
        // A provider with one model can be named alone.
        assert_eq!(
            select_model(&file, Some("claude-code")).unwrap().name,
            "claude-sonnet-5"
        );
        let several = select_model(&file, Some("ollama")).unwrap_err().to_string();
        assert!(several.contains("ollama/big"), "{several}");
        let unknown = select_model(&file, Some("nope/x")).unwrap_err().to_string();
        assert!(unknown.contains("claude-code/claude-sonnet-5"), "{unknown}");
    }

    #[test]
    fn builds_backends_and_refuses_unsupported_packages() {
        let file = LlmFile::parse(LLM_JSON).unwrap();
        let by_name = |name: &str| file.models.iter().find(|m| m.full_name() == name).unwrap();
        assert_eq!(
            backend_for(by_name("ollama/big")).unwrap().id(),
            "ollama/big"
        );
        assert_eq!(
            backend_for(by_name("claude-code/claude-sonnet-5"))
                .unwrap()
                .id(),
            "claude-code/claude-sonnet-5"
        );
        let err = backend_for(by_name("native/m")).err().unwrap().to_string();
        assert!(err.contains("not supported"), "{err}");
        assert_eq!(
            nested(by_name("ollama/big"), "body", "max_tokens"),
            Some(&json!(4000))
        );
        assert_eq!(
            nested(by_name("ollama/big"), "settings", "timeout"),
            Some(&json!(1000))
        );
    }

    #[test]
    fn body_fields_from_llm_json_are_sent() {
        let file = LlmFile::parse(
            r#"{"providers": {"p": {"package": "aisdk:@ai-sdk/openai-compatible",
                "settings": {"baseURL": "http://localhost:1/v1"}, "body": {"reasoning_effort": "low", "max_tokens": 100},
                "models": {"m": {"body": {"max_tokens": 4000}}, "plain": {}}}}}"#,
        )
        .unwrap();
        let by_name = |name: &str| file.models.iter().find(|m| m.name == name).unwrap();
        let body = body_of(by_name("m"));
        assert_eq!(
            body["reasoning_effort"], "low",
            "the provider's field is inherited"
        );
        assert_eq!(body["max_tokens"], 4000, "the model's value wins");
        assert_eq!(body_of(by_name("plain"))["max_tokens"], 100);
    }

    #[test]
    fn a_reply_cut_off_at_the_cap_is_not_retried() {
        struct CutOff(std::sync::atomic::AtomicUsize);
        impl Llm for CutOff {
            fn id(&self) -> &str {
                "p/reasoner"
            }
            fn complete(&self, _: &Request, _: &str) -> Result<Reply> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(Reply {
                    text: String::new(),
                    truncated: true,
                    ..Reply::default()
                })
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        let model = CutOff(std::sync::atomic::AtomicUsize::new(0));
        let err = Runner::new(&model, &wd)
            .call(&request("a"), &|_| vec![])
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("cut off at the token cap") && err.contains("reasoning_effort"),
            "{err}"
        );
        assert_eq!(model.0.load(Ordering::Relaxed), 1, "no retry");
    }

    #[test]
    fn the_schema_is_sent_without_its_draft_url() {
        let schema = json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "$id": "x", "type": "object", "$defs": {"a": {"type": "string"}}});
        let sent = wire_schema(&schema);
        assert_eq!(
            sent,
            json!({"type": "object", "$defs": {"a": {"type": "string"}}})
        );
    }

    #[test]
    fn extracts_json_from_wrapped_replies() {
        assert_eq!(extract_json("{\"n\": 1}").unwrap(), json!({"n": 1}));
        assert_eq!(
            extract_json("Here:\n```json\n{\"n\": 2}\n```\n").unwrap(),
            json!({"n": 2})
        );
        assert!(extract_json("no json").is_err());
    }

    #[test]
    fn caches_valid_replies() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        let fake = FakeLlm::new(|_, _| "{\"n\": 7}".to_string());
        let runner = Runner::new(&fake, &wd);
        assert!(!runner.is_cached(&request("a")));
        assert_eq!(
            runner.call(&request("a"), &|_| vec![]).unwrap(),
            json!({"n": 7})
        );
        assert_eq!(
            runner.call(&request("a"), &|_| vec![]).unwrap(),
            json!({"n": 7})
        );
        assert_eq!(fake.call_count(), 1, "second call is a cache hit");
        assert_eq!(runner.usage().cache_hits, 1);
        runner.call(&request("b"), &|_| vec![]).unwrap();
        assert_eq!(
            fake.call_count(),
            2,
            "a different prompt is a different key"
        );
    }

    #[test]
    fn retries_with_the_errors_then_succeeds() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        // First reply breaks the schema; the retry prompt carries the error.
        let fake = FakeLlm::new(|_, user| {
            if user.contains("previous reply was rejected") {
                assert!(
                    user.contains("/n"),
                    "the retry names the failing path: {user}"
                );
                "{\"n\": 3}".to_string()
            } else {
                "{\"n\": \"three\"}".to_string()
            }
        });
        let runner = Runner::new(&fake, &wd);
        assert_eq!(
            runner.call(&request("a"), &|_| vec![]).unwrap(),
            json!({"n": 3})
        );
        assert_eq!(fake.call_count(), 2);
        assert_eq!(runner.usage().retries, 1);
    }

    #[test]
    fn gives_up_after_retries_and_reports_the_stage_check() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        let fake = FakeLlm::new(|_, _| "{\"n\": 1}".to_string());
        let runner = Runner::new(&fake, &wd);
        let err = runner
            .call(&request("a"), &|_| {
                vec!["[abc1234]: commit abc1234 does not exist".to_string()]
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("abc1234"), "{err}");
        assert_eq!(fake.call_count(), 3, "one call and two retries");
        assert!(
            !runner.is_cached(&request("a")),
            "an invalid reply is never cached"
        );
    }

    #[test]
    fn call_all_keeps_order() {
        let tmp = tempfile::tempdir().unwrap();
        let wd = Workdir::new(tmp.path());
        let fake = FakeLlm::new(|request, _| format!("{{\"n\": {}}}", request.user));
        let runner = Runner::new(&fake, &wd);
        let requests: Vec<Request> = (0..9).map(|i| request(&i.to_string())).collect();
        let values = runner.call_all(&requests, &|_, _| vec![]).unwrap();
        assert_eq!(values, (0..9).map(|i| json!({"n": i})).collect::<Vec<_>>());
    }
}
