//! Text → text with Qwen through Ollama on localhost (CLAUDE.md rule 2/3). Features open a
//! `TextSession` (their turn in the AI queue, Whisper unloaded first) and call `complete` on it;
//! every call streams, sets `num_ctx` explicitly and writes one `ai_log` row.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::error::AppError;
use crate::events::{OllamaPullFinished, OllamaPullProgress};
use crate::kernel::ai::cloud;
use crate::kernel::ai::log::{self as ai_log, AiLogEntry};
use crate::kernel::ai::queue::{AiQueue, Lane, Task, Turn};
use crate::kernel::ai::resources;
use crate::kernel::ai::whisper::WhisperEngine;
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

const BASE: &str = "http://localhost:11434";

/// How long Ollama may stay silent in a chat: it sends nothing until it has read the whole prompt.
/// Short by default, since most jobs can't be stopped and hold the AI queue meanwhile.
const SILENCE_LIMIT: Duration = Duration::from_secs(3 * 60);
/// The same for a job with a Stop (`TextSession::patient`): on a 16 GB Mac short of memory a long
/// prompt outlasted the three minutes (D-087).
const PATIENT_SILENCE_LIMIT: Duration = Duration::from_secs(20 * 60);
/// Ollama's port: what reaches the model goes through the gateway, never around it (rule 2).
pub const PORT: u16 = 11434;
/// The text model until the user picks another in Settings → Models (D-027).
pub const DEFAULT_MODEL: &str = "qwen3.5:4b";
/// App setting holding the picked model.
pub const MODEL_SETTING: &str = "ollama_model";
/// The picked model ("" = default); loaded at launch, changed by `select`.
static SELECTED: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// What each model can do, as Ollama reports it (`/api/show`), asked once per model (D-050).
static CAPS: std::sync::Mutex<Vec<(String, Caps)>> = std::sync::Mutex::new(Vec::new());

/// The part of a model's card the app adapts to: whether it can think, and its context length.
#[derive(Debug, Clone, Copy)]
struct Caps {
    thinking: bool,
    context: u32,
}

/// A model's abilities; a model Ollama can't describe is assumed to think and to take our context
/// (the old behaviour), so a failed lookup never makes a run worse.
async fn caps(model: &str) -> Caps {
    let known = CAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(name, _)| name == model)
        .map(|(_, caps)| *caps);
    if let Some(caps) = known {
        return caps;
    }
    let fallback = Caps {
        thinking: true,
        context: NUM_CTX,
    };
    let Ok(client) = client(Duration::from_secs(10)) else {
        return fallback;
    };
    let shown: Option<serde_json::Value> = match client
        .post(format!("{BASE}/api/show"))
        .json(&serde_json::json!({ "model": model }))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response.json().await.ok(),
        _ => None,
    };
    let Some(shown) = shown else {
        return fallback;
    };
    let caps = Caps {
        thinking: shown["capabilities"]
            .as_array()
            .is_none_or(|all| all.iter().any(|c| c == "thinking")),
        context: shown["model_info"]
            .as_object()
            .and_then(|info| {
                info.iter()
                    .find(|(key, _)| key.ends_with(".context_length"))
                    .and_then(|(_, v)| v.as_u64())
            })
            .map_or(NUM_CTX, |n| n.min(u64::from(NUM_CTX)) as u32),
    };
    CAPS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((model.to_owned(), caps));
    caps
}

/// The model the last text session ran on — the one Ollama may still hold in memory (D-038).
static LOADED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The text model every call uses.
pub fn model() -> String {
    let picked = SELECTED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if picked.is_empty() {
        DEFAULT_MODEL.to_owned()
    } else {
        picked.clone()
    }
}

/// Uses `name` from now on (the caller stores it as `MODEL_SETTING`).
pub fn use_model(name: &str) {
    *SELECTED
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = name.to_owned();
}

/// Ollama model names: letters, digits and `._:/-` (e.g. `qwen3.5:9b`, `library/qwen3:4b`).
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:/-".contains(c))
}
/// Context window asked of Ollama for every call (fits the 9B model on 16 GB with Whisper unloaded).
pub const NUM_CTX: u32 = 32_768;
/// How long Ollama keeps Qwen loaded after a call (several calls per summary reuse it).
const KEEP_ALIVE: &str = "5m";
/// The same while the owner works on the Mac at a gentle pace: its 8–9 GB go back sooner (D-048).
const KEEP_ALIVE_GENTLE: &str = "1m";
/// Sampling temperature unless a session sets its own.
const TEMPERATURE: f32 = 0.3;

#[derive(Debug, Clone, Serialize, Type)]
pub struct OllamaStatus {
    pub running: bool,
    /// The selected model is pulled.
    pub model_installed: bool,
    /// The selected model.
    pub model: String,
    /// Every text model Ollama has, for the picker (embedding models aren't text models).
    pub installed: Vec<InstalledModel>,
    /// The embedding model for search by meaning is pulled (D-053).
    pub embed_installed: bool,
    /// The cloud model text jobs run on instead ("Claude Opus 5.5"), None on this Mac (D-107).
    pub cloud_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct InstalledModel {
    pub name: String,
    pub size_mb: u32,
}

/// A client that never uses HTTP(S)_PROXY / ALL_PROXY: meeting text must not leave the Mac
/// through an environment proxy (rule 3).
fn client(read_timeout: Duration) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(read_timeout)
        .build()?)
}

/// The embedding model behind search by meaning (D-053): multilingual, so Vietnamese and English
/// meet in one space; 1024 numbers per text.
pub const EMBED_MODEL: &str = "bge-m3";
/// Texts per request.
const EMBED_BATCH: usize = 16;

/// `bge-m3` and `bge-m3:latest` are the same model.
pub fn is_embed_model(name: &str) -> bool {
    name == EMBED_MODEL || name.strip_suffix(":latest") == Some(EMBED_MODEL)
}

/// An embedding model can't write: kept out of every text-model list.
fn is_embedding(name: &str) -> bool {
    name.starts_with("bge-m3") || name.contains("embed")
}

/// Vectors for `texts` from the embedding model, in order (D-053). Takes no queue turn itself: a
/// search's one short text runs beside anything, and the background indexer holds a turn around
/// its calls. The model (1.2 GB) leaves memory two minutes after its last use.
pub async fn embed(texts: &[String], timeout: Duration) -> Result<Vec<Vec<f32>>> {
    #[derive(Deserialize)]
    struct Embedded {
        embeddings: Vec<Vec<f32>>,
    }
    let client = client(timeout)?;
    let mut out = Vec::with_capacity(texts.len());
    for batch in texts.chunks(EMBED_BATCH) {
        let response = client
            .post(format!("{BASE}/api/embed"))
            .json(&serde_json::json!({ "model": EMBED_MODEL, "input": batch, "keep_alive": "2m" }))
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    // Another job holds Ollama (a summary being written): not a failure of Ollama.
                    AppError::new(
                        "ollama_busy",
                        "Ollama is busy with another job — try again in a moment",
                    )
                } else {
                    AppError::new(
                        "ollama_unavailable",
                        "Ollama isn't running — open the Ollama app and try again",
                    )
                }
            })?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            bail!(AppError::new(
                "model_missing",
                format!(
                    "{EMBED_MODEL} isn't downloaded yet (Settings → Models → Search by meaning)"
                )
            ));
        }
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            bail!("Ollama returned {status}: {text}");
        }
        let embedded: Embedded = response.json().await?;
        if embedded.embeddings.len() != batch.len() {
            bail!(
                "Ollama returned {} vectors for {} texts",
                embedded.embeddings.len(),
                batch.len()
            );
        }
        out.extend(embedded.embeddings);
    }
    Ok(out)
}

/// Is Ollama reachable, and is the model pulled?
pub async fn status() -> OllamaStatus {
    #[derive(Deserialize)]
    struct Tags {
        models: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Tag {
        name: String,
        #[serde(default)]
        size: u64,
    }
    let model = model();
    let down = || OllamaStatus {
        running: false,
        model_installed: false,
        model: model.clone(),
        installed: Vec::new(),
        embed_installed: false,
        cloud_model: cloud::text_model().map(|m| cloud::label(&m)),
    };
    let Ok(client) = client(Duration::from_secs(2)) else {
        return down();
    };
    let tags = client
        .get(format!("{BASE}/api/tags"))
        .timeout(Duration::from_secs(2))
        .send()
        .await;
    match tags {
        Ok(response) => {
            let mut installed: Vec<InstalledModel> = response
                .json::<Tags>()
                .await
                .map(|t| t.models)
                .unwrap_or_default()
                .into_iter()
                .map(|m| InstalledModel {
                    name: m.name,
                    size_mb: (m.size / 1_000_000) as u32,
                })
                .collect();
            installed.sort_by(|a, b| a.name.cmp(&b.name));
            let embed_installed = installed.iter().any(|m| is_embed_model(&m.name));
            installed.retain(|m| !is_embedding(&m.name));
            OllamaStatus {
                running: true,
                model_installed: installed.iter().any(|m| m.name == model),
                model,
                installed,
                embed_installed,
                cloud_model: cloud::text_model().map(|m| cloud::label(&m)),
            }
        }
        Err(_) => down(),
    }
}

/// One pull at a time (the onboarding button can't start two), and which model it is.
static PULLING: AtomicBool = AtomicBool::new(false);
static PULLING_NAME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Asks Ollama to download Qwen in the background (Ollama fetches it; New Dawn only talks to
/// localhost). Progress: `OllamaPullProgress` in MB; the end: `OllamaPullFinished`.
pub fn start_pull(app: &AppHandle, name: &str) -> Result<()> {
    if !valid_name(name) {
        bail!(AppError::invalid(
            "That isn't an Ollama model name (e.g. qwen3.5:9b)"
        ));
    }
    {
        let mut current = PULLING_NAME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if PULLING.load(Ordering::Acquire) {
            if *current == name {
                return Ok(()); // already running: the caller just listens to its progress
            }
            bail!(AppError::new(
                "busy",
                format!("{current} is downloading — try again when it's done")
            ));
        }
        PULLING.store(true, Ordering::Release);
        name.clone_into(&mut current);
    }
    let (app, name) = (app.clone(), name.to_owned());
    tauri::async_runtime::spawn(async move {
        /// Clears the flag however the task ends (a panic included).
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                PULLING.store(false, Ordering::Release);
            }
        }
        let done = Done;
        let result = pull(&app, &name).await;
        drop(done);
        forget_caps(&name); // a new pull of a tag can be a different model
        if let Err(err) = &result {
            tracing::warn!("model pull ended: {err:#}");
        }
        let _ = OllamaPullFinished {
            model: name,
            error: result.err().map(AppError::from),
        }
        .emit(&app);
    });
    Ok(())
}

async fn pull(app: &AppHandle, name: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Line {
        #[serde(default)]
        status: String,
        total: Option<u64>,
        completed: Option<u64>,
        error: Option<String>,
    }
    // A long read timeout: Ollama can go quiet while it verifies a multi-GB layer.
    let response = client(Duration::from_secs(300))?
        .post(format!("{BASE}/api/pull"))
        .json(&serde_json::json!({ "model": name, "stream": true }))
        .send()
        .await
        .map_err(|_| AppError::new("ollama_unavailable", "Ollama isn't running"))?;
    if !response.status().is_success() {
        bail!(AppError::new(
            "ollama_error",
            format!("Ollama returned {}", response.status())
        ));
    }
    let mut stream = response.bytes_stream();
    let mut buffer = Vec::new();
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut last_status = String::new();
    while let Some(bytes) = stream.next().await {
        buffer.extend_from_slice(&bytes.context("reading from Ollama")?);
        while let Some(newline) = buffer.iter().position(|b| *b == b'\n') {
            let raw: Vec<u8> = buffer.drain(..=newline).collect();
            if raw.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let line: Line = serde_json::from_slice(&raw).context("reading Ollama's reply")?;
            if let Some(error) = line.error {
                bail!(AppError::new("ollama_error", error));
            }
            if line.status == "success" {
                return Ok(());
            }
            if last.elapsed() >= Duration::from_millis(250) || line.status != last_status {
                last = Instant::now();
                last_status.clone_from(&line.status);
                let mb = |b: Option<u64>| (b.unwrap_or(0) / 1_000_000) as u32;
                let _ = OllamaPullProgress {
                    model: name.to_owned(),
                    status: line.status,
                    completed_mb: mb(line.completed),
                    total_mb: mb(line.total),
                }
                .emit(app);
            }
        }
    }
    bail!(AppError::new(
        "ollama_error",
        "Ollama stopped before the download finished"
    ))
}

/// Picks the text model (must already be in Ollama) and remembers it.
/// Waits for the AI queue, so a running summary finishes with the model it started with.
pub async fn select(app: &AppHandle, name: &str) -> Result<OllamaStatus> {
    if !valid_name(name) {
        bail!(AppError::invalid("That isn't an Ollama model name"));
    }
    // Foreground, like a summary: it waits for a running one rather than interrupting it.
    let _turn = app
        .state::<AiQueue>()
        .inner()
        .acquire(Lane::Foreground, Task::new("Switching the text model"))
        .await;
    if !status().await.installed.iter().any(|m| m.name == name) {
        bail!(AppError::invalid(format!(
            "Download {name} before choosing it"
        )));
    }
    unload().await; // the old one leaves memory
    app.state::<crate::kernel::hub::Hub>()
        .set_app_setting(MODEL_SETTING, name)
        .await?;
    use_model(name);
    Ok(status().await)
}

/// Deletes a model from Ollama. Waits for the AI queue, so it never pulls the model out from
/// under a running summary.
pub async fn remove(app: &AppHandle, name: &str) -> Result<()> {
    if !valid_name(name) {
        bail!(AppError::invalid("That isn't an Ollama model name"));
    }
    if name == model() {
        bail!(AppError::invalid(
            "This model writes the summaries — choose another one first"
        ));
    }
    let _turn = app
        .state::<AiQueue>()
        .inner()
        .acquire(Lane::Foreground, Task::new("Removing a text model"))
        .await;
    let response = client(Duration::from_secs(30))?
        .delete(format!("{BASE}/api/delete"))
        .json(&serde_json::json!({ "model": name }))
        .send()
        .await
        .map_err(|_| AppError::new("ollama_unavailable", "Ollama isn't running"))?;
    if !response.status().is_success() {
        bail!(AppError::new(
            "ollama_error",
            format!("Ollama couldn't remove {name} ({})", response.status())
        ));
    }
    forget_caps(name);
    Ok(())
}

fn forget_caps(model: &str) {
    CAPS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|(name, _)| name != model);
}

/// Asks Ollama to drop its models from memory now (before Whisper loads): the text models and the
/// embedding model. Best effort.
pub async fn unload() {
    unload_text().await;
    unload_one(EMBED_MODEL).await;
}

/// Drops the text models only (before the search indexer embeds): the app's and the one the last
/// session used, which may be an agent's own. Best effort.
pub async fn unload_text() {
    let last = std::mem::take(
        &mut *LOADED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    let app = model();
    if !last.is_empty() && last != app {
        unload_one(&last).await;
    }
    unload_one(&app).await;
}

/// Asks Ollama to load `name` now (an empty chat with the session's `num_ctx`, so the first real
/// call neither waits for the load nor reloads). Best effort.
pub async fn preload(name: String, num_ctx: u32) {
    let body = serde_json::json!({
        "model": name,
        "messages": [],
        "keep_alive": KEEP_ALIVE,
        "options": { "num_ctx": num_ctx },
    });
    if let Ok(client) = client(Duration::from_secs(120)) {
        let _ = client
            .post(format!("{BASE}/api/chat"))
            .json(&body)
            .send()
            .await;
    }
}

async fn unload_one(name: &str) {
    let body = serde_json::json!({ "model": name, "keep_alive": 0 });
    if let Ok(client) = client(Duration::from_secs(10)) {
        let _ = client
            .post(format!("{BASE}/api/generate"))
            .timeout(Duration::from_secs(10))
            .json(&body)
            .send()
            .await;
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub role: &'static str, // system | user | assistant
    pub content: String,
}

pub struct Request {
    pub messages: Vec<Message>,
    pub think: bool,
    /// Cap on generated tokens (thinking included) so a runaway answer can't hold the queue.
    pub max_tokens: u32,
}

pub struct Completion {
    pub content: String,
}

/// A tool the model called in a chat turn: its name and arguments (D-070).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub name: String,
    pub arguments: serde_json::Value,
}

/// A chat turn's answer: its words, or the tools it calls first.
#[derive(Debug, Clone)]
pub struct ChatReply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
}

/// What one streamed call gave.
#[derive(Debug)]
pub struct Streamed {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub prompt_tokens: u32,
    pub output_tokens: u32,
}

/// A feature's turn with the text model: holds the AI queue so nothing else runs meanwhile; a long
/// one lets a higher lane go first at its checkpoints (`make_way`, D-048).
pub struct TextSession<'a> {
    turn: Turn<'a>,
    pool: SqlitePool,
    meeting_id: Option<String>,
    /// Which agent is talking, for `ai_log` (D-035).
    agent: Option<&'static str>,
    /// Fixed for the whole session (a pick in Settings waits for the queue anyway).
    model: String,
    temperature: f32,
    /// Context window for every call of the session (a change makes Ollama reload the model).
    num_ctx: u32,
    keep_alive: &'static str,
    silence_limit: Duration,
    /// Claude or Gemini instead of Ollama, when the owner chose one (D-107).
    cloud: Option<cloud::Target>,
    /// A cloud model's effort ("low" … "high"); None: high when thinking is asked, else low.
    effort: Option<&'static str>,
}

/// Waits for a turn in `lane`, checks Ollama, and unloads Whisper (never two models at once).
/// `model`: an agent's own model (D-038); None = the app's selected one. `task` is what the AI
/// activity list shows.
pub async fn session<'a>(
    app: &'a AppHandle,
    pool: SqlitePool,
    meeting_id: Option<&str>,
    model: Option<String>,
    lane: Lane,
    task: Task,
) -> Result<TextSession<'a>> {
    let turn = resources::acquire(app, lane, task).await;
    // In Claude or Gemini mode every text job goes there, the agent's own model aside (D-107);
    // nothing is loaded on the Mac for it.
    if let Some(target) = cloud::target(&app.state::<crate::kernel::hub::Hub>())? {
        let mut session = session_on(turn, pool, meeting_id, target.model.clone()).await;
        session.cloud = Some(target);
        return Ok(session);
    }
    let ollama = status().await;
    if !ollama.running {
        bail!(AppError::new(
            "ollama_unavailable",
            "Ollama isn't running — open the Ollama app and try again"
        ));
    }
    let has = |name: &str| ollama.installed.iter().any(|m| m.name == name);
    // An agent's model that was removed falls back to the app's, rather than failing the run.
    let chosen = match model.filter(|m| !m.is_empty()) {
        Some(m) if has(&m) => m,
        Some(m) => {
            tracing::warn!("agent model {m} isn't installed; using {}", ollama.model);
            ollama.model.clone()
        }
        None => ollama.model.clone(),
    };
    if !has(&chosen) {
        bail!(AppError::new(
            "ollama_model_missing",
            format!("Ollama doesn't have {chosen} yet — download it in Settings → Models")
        ));
    }
    app.state::<WhisperEngine>().unload_now();
    let mut session = session_on(turn, pool, meeting_id, chosen).await;
    if resources::go_easy(app).await {
        session.keep_alive = KEEP_ALIVE_GENTLE;
    }
    Ok(session)
}

/// A session on a turn the caller already holds, with Whisper left loaded: the live worker keeps
/// both models for its whole session (D-041). `model` must be installed (see `status`).
pub async fn session_on<'a>(
    turn: Turn<'a>,
    pool: SqlitePool,
    meeting_id: Option<&str>,
    model: String,
) -> TextSession<'a> {
    if !model.starts_with("claude-") && !model.starts_with("gemini-") {
        only_loaded(&model).await;
    }
    TextSession {
        turn,
        pool,
        meeting_id: meeting_id.map(str::to_owned),
        agent: None,
        model,
        temperature: TEMPERATURE,
        num_ctx: NUM_CTX,
        keep_alive: KEEP_ALIVE,
        silence_limit: SILENCE_LIMIT,
        cloud: None,
        effort: None,
    }
}

/// Never two text models at once: drops the one the last session ran on when `model` differs.
async fn only_loaded(model: &str) {
    let previous = std::mem::replace(
        &mut *LOADED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        model.to_owned(),
    );
    if !previous.is_empty() && previous != model {
        unload_one(&previous).await;
    }
}

#[cfg(test)]
mod name_tests {
    #[test]
    fn model_names_are_checked() {
        assert!(super::valid_name("qwen3.5:9b"));
        assert!(super::valid_name("library/qwen3:4b-q4_K_M"));
        assert!(!super::valid_name(""));
        assert!(!super::valid_name("qwen; rm -rf"));
        assert!(!super::valid_name("a b"));
    }
}

#[cfg(test)]
impl<'a> TextSession<'a> {
    /// A session for tests: the caller supplies the queue turn (no AppHandle needed).
    pub fn for_test(turn: Turn<'a>, pool: SqlitePool) -> Self {
        Self {
            turn,
            pool,
            meeting_id: None,
            agent: None,
            model: model(),
            temperature: TEMPERATURE,
            num_ctx: NUM_CTX,
            keep_alive: KEEP_ALIVE,
            silence_limit: SILENCE_LIMIT,
            cloud: None,
            effort: None,
        }
    }

    /// The same session on a cloud model (the comparison runs, D-107).
    pub fn on_cloud(mut self, target: cloud::Target) -> Self {
        self.model = target.model.clone();
        self.cloud = Some(target);
        self
    }
}

impl TextSession<'_> {
    /// The model this session talks to.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Whether this session reads a whole meeting in one call (Claude Opus or Sonnet, Gemini) rather
    /// than in windows (the Mac's model, Claude Haiku), D-107.
    pub fn reads_whole(&self) -> bool {
        self.cloud.is_some() && cloud::reads_whole(&self.model)
    }

    /// Whether this session talks to Claude or Gemini.
    pub fn is_cloud(&self) -> bool {
        self.cloud.is_some()
    }

    /// A higher lane waits for the AI: a long run should `make_way` at its next checkpoint.
    pub fn wanted(&self) -> bool {
        self.turn.wanted()
    }

    /// At a checkpoint: lets waiting higher-lane jobs use the AI, then goes on with this model
    /// (the jobs that went first may have loaded another one, D-048).
    pub async fn make_way(&mut self) {
        if self.turn.wanted() {
            self.turn.make_way().await;
            if self.cloud.is_none() {
                only_loaded(&self.model).await;
            }
        }
    }

    /// Tags the calls that follow with the agent making them (one session can serve several
    /// agents in a row, so the queue is held once and Whisper isn't reloaded in between).
    pub fn for_agent(&mut self, agent: &'static str) -> &mut Self {
        self.agent = Some(agent);
        self
    }

    /// For a long job the owner can stop: Ollama may stay silent much longer before it fails.
    pub fn patient(&mut self) -> &mut Self {
        self.silence_limit = PATIENT_SILENCE_LIMIT;
        self
    }

    /// Sampling temperature for the calls that follow (live translation runs cooler).
    pub fn set_temperature(&mut self, temperature: f32) -> &mut Self {
        self.temperature = temperature;
        self
    }

    /// A cloud model's effort for the calls that follow (None: from each request's `think`). The
    /// Mac's model ignores it.
    pub fn set_effort(&mut self, effort: Option<&'static str>) -> &mut Self {
        self.effort = effort;
        self
    }

    /// Context window for the calls that follow; set it before the first (live asks less, so the
    /// fast model fits beside Whisper).
    pub fn set_num_ctx(&mut self, num_ctx: u32) -> &mut Self {
        self.num_ctx = num_ctx;
        self
    }

    /// One streamed `/api/chat` call. `on_token` gets the running count of generated tokens.
    /// Errors with `context_overflow` if the prompt filled the context (Ollama truncates silently).
    pub async fn complete(
        &self,
        request: Request,
        cancel: &AtomicBool,
        on_token: impl FnMut(u32) + Send,
    ) -> Result<Completion> {
        self.complete_as(request, None, cancel, on_token).await
    }

    /// `complete`, the answer held to a JSON `schema` (Ollama's `format`, Claude's and Gemini's
    /// structured output).
    pub async fn complete_as(
        &self,
        request: Request,
        schema: Option<&serde_json::Value>,
        cancel: &AtomicBool,
        mut on_token: impl FnMut(u32) + Send,
    ) -> Result<Completion> {
        if cancel.load(Ordering::Relaxed) {
            bail!(AppError::new("cancelled", "Summary cancelled"));
        }
        let started = Instant::now();
        let messages = serde_json::to_value(&request.messages)?;
        // Dropping the call on Cancel closes the connection, which stops Ollama too.
        let result = tokio::select! {
            result = self.call(messages, None, request.think, request.max_tokens, schema, cancel, &mut on_token) => result,
            () = cancelled(cancel) => Err(AppError::new("cancelled", "Summary cancelled").into()),
        };
        let overflow = self.overflowed(&result).await;
        self.log("complete", started, &result, overflow).await;
        if overflow {
            bail!(AppError::new(
                "context_overflow",
                "The prompt filled the model's context"
            ));
        }
        result.map(|r| Completion { content: r.content })
    }

    /// One streamed `/api/chat` turn with tools (D-070): the model answers, or calls tools for
    /// the caller to run and answer in the next turn. `messages` are Ollama's chat messages as
    /// they go — system, user, the assistant's with its tool calls, the tools' results. Logged
    /// like `complete`; thinking off (a turn waits on it).
    pub async fn chat(&self, messages: Vec<serde_json::Value>, tools: &serde_json::Value, max_tokens: u32) -> Result<ChatReply> {
        let started = Instant::now();
        let cancel = AtomicBool::new(false);
        let result = self.call(serde_json::Value::Array(messages), Some(tools), false, max_tokens, None, &cancel, &mut |_| {}).await;
        let overflow = self.overflowed(&result).await;
        self.log("complete", started, &result, overflow).await;
        if overflow {
            bail!(AppError::new(
                "context_overflow",
                "The conversation filled the model's context — start a new chat"
            ));
        }
        result.map(|r| ChatReply { content: r.content, tool_calls: r.tool_calls })
    }

    /// Ollama truncates an over-long prompt silently: a full context counts as an overflow, the
    /// token counts kept in the log row that explains it.
    async fn overflowed(&self, result: &Result<Streamed>) -> bool {
        if self.cloud.is_some() {
            return false; // a cloud model says so itself, and its context is a million tokens
        }
        let num_ctx = self.num_ctx.min(caps(&self.model).await.context);
        matches!(result, Ok(c) if c.prompt_tokens + 16 >= num_ctx)
    }

    async fn log(&self, kind: &'static str, started: Instant, result: &Result<Streamed>, overflow: bool) {
        let (status, error, prompt_tokens, output_tokens) = match result {
            Ok(c) if overflow => (
                "error",
                Some("context_overflow".to_owned()),
                Some(c.prompt_tokens),
                Some(c.output_tokens),
            ),
            Ok(c) => ("ok", None, Some(c.prompt_tokens), Some(c.output_tokens)),
            Err(err)
                if err
                    .downcast_ref::<AppError>()
                    .is_some_and(|e| e.code == "cancelled") =>
            {
                ("cancelled", None, None, None)
            }
            Err(err) => ("error", Some(format!("{err:#}")), None, None),
        };
        let entry = AiLogEntry {
            kind,
            agent: self.agent,
            model: &self.model,
            meeting_id: self.meeting_id.as_deref(),
            duration_ms: started.elapsed().as_millis() as u32,
            status,
            error,
            prompt_tokens,
            output_tokens,
        };
        if let Err(err) = ai_log::record(&self.pool, entry).await {
            tracing::warn!("could not write ai_log: {err:#}");
        }
    }

    /// One call, to the cloud model when the session has one, else to Ollama.
    #[allow(clippy::too_many_arguments)]
    async fn call(
        &self,
        messages: serde_json::Value,
        tools: Option<&serde_json::Value>,
        think: bool,
        max_tokens: u32,
        schema: Option<&serde_json::Value>,
        cancel: &AtomicBool,
        on_token: &mut (impl FnMut(u32) + Send),
    ) -> Result<Streamed> {
        match &self.cloud {
            Some(target) => {
                let effort = self.effort.unwrap_or(if think { "high" } else { "low" });
                cloud::call(target, &messages, tools, effort, max_tokens, schema, on_token).await
            }
            None => self.stream(messages, tools, think, max_tokens, schema, cancel, on_token).await,
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream(
        &self,
        messages: serde_json::Value,
        tools: Option<&serde_json::Value>,
        think: bool,
        max_tokens: u32,
        schema: Option<&serde_json::Value>,
        cancel: &AtomicBool,
        on_token: &mut impl FnMut(u32),
    ) -> Result<Streamed> {
        #[derive(Deserialize)]
        struct Chunk {
            #[serde(default)]
            message: Option<ChunkMessage>,
            #[serde(default)]
            done: bool,
            prompt_eval_count: Option<u32>,
            eval_count: Option<u32>,
            done_reason: Option<String>,
            error: Option<String>,
        }
        #[derive(Deserialize)]
        struct ChunkMessage {
            #[serde(default)]
            content: String,
            #[serde(default)]
            tool_calls: Vec<ChunkToolCall>,
        }
        #[derive(Deserialize)]
        struct ChunkToolCall {
            function: ChunkFunction,
        }
        #[derive(Deserialize)]
        struct ChunkFunction {
            name: String,
            #[serde(default)]
            arguments: serde_json::Value,
        }

        let caps = caps(&self.model).await;
        let mut body = serde_json::json!({
            "model": self.model,
            "messages": messages,
            "stream": true,
            // A model that can't think is never asked to (Ollama refuses), and never more context
            // than it has (D-050).
            "think": think && caps.thinking,
            "keep_alive": self.keep_alive,
            "options": { "num_ctx": self.num_ctx.min(caps.context), "num_predict": max_tokens, "temperature": self.temperature },
        });
        if let Some(tools) = tools {
            body["tools"] = tools.clone();
        }
        if let Some(schema) = schema {
            body["format"] = schema.clone();
        }
        let response = client(self.silence_limit)?
            .post(format!("{BASE}/api/chat"))
            .json(&body)
            .send()
            .await
            .map_err(|err| chat_error(err, "calling Ollama", self.silence_limit))?;
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            bail!(AppError::new(
                "ollama_error",
                format!("Ollama returned {status}: {text}")
            ));
        }

        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();
        let mut content = String::new();
        let mut tool_calls = Vec::new();
        let mut tokens = 0u32;
        let (mut prompt_tokens, mut output_tokens) = (0, 0);
        let mut truncated = false;
        while let Some(bytes) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                bail!(AppError::new("cancelled", "Summary cancelled"));
            }
            buffer.extend_from_slice(&bytes.map_err(|err| chat_error(err, "reading from Ollama", self.silence_limit))?);
            while let Some(newline) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=newline).collect();
                if line.iter().all(u8::is_ascii_whitespace) {
                    continue;
                }
                let chunk: Chunk =
                    serde_json::from_slice(&line).context("reading Ollama's reply")?;
                if let Some(error) = chunk.error {
                    bail!(AppError::new("ollama_error", error));
                }
                if let Some(message) = chunk.message {
                    content.push_str(&message.content);
                    // A call without arguments is echoed back with an empty object, not null.
                    tool_calls.extend(message.tool_calls.into_iter().map(|c| ToolCall { name: c.function.name, arguments: if c.function.arguments.is_null() { serde_json::json!({}) } else { c.function.arguments } }));
                }
                tokens += 1; // one streamed chunk ≈ one token (thinking included)
                on_token(tokens);
                if chunk.done {
                    prompt_tokens = chunk.prompt_eval_count.unwrap_or(0);
                    output_tokens = chunk.eval_count.unwrap_or(tokens);
                    truncated = chunk.done_reason.as_deref() == Some("length");
                }
            }
        }
        if truncated {
            bail!(AppError::new(
                "output_truncated",
                "The answer hit its length limit before finishing"
            ));
        }
        Ok(Streamed {
            content: strip_think(&content),
            tool_calls,
            prompt_tokens,
            output_tokens,
        })
    }
}

/// Resolves once `cancel` is set.
async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// A chat's failure: a timeout in words, since the owner reads it; anything else as it came.
fn chat_error(err: reqwest::Error, doing: &'static str, limit: Duration) -> anyhow::Error {
    if err.is_timeout() && !err.is_connect() {
        let minutes = limit.as_secs() / 60;
        AppError::new(
            "ollama_busy",
            format!("Ollama gave no answer for {minutes} minutes. If the Mac is short of memory, close some apps and try again."),
        )
        .into()
    } else {
        anyhow::Error::new(err).context(doing)
    }
}

/// Removes `<think>…</think>` blocks a model may leave inline in its answer.
pub fn strip_think(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</think>") {
            Some(end) => rest = &rest[start + end + "</think>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_silent_ollama_reads_in_words() {
        // Accepts the call and never answers, as Ollama does while it reads a long prompt.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let silent = tokio::spawn(async move {
            let _held = listener.accept().await;
            std::future::pending::<()>().await;
        });
        let err = client(Duration::from_millis(100))
            .unwrap()
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .await
            .unwrap_err();
        silent.abort();
        let err = chat_error(err, "calling Ollama", PATIENT_SILENCE_LIMIT);
        assert!(err.downcast_ref::<AppError>().is_some_and(|e| e.code == "ollama_busy"), "{err:#}");
        assert!(format!("{err:#}").contains("no answer for 20 minutes"), "{err:#}");
    }

    #[test]
    fn strips_think_blocks() {
        assert_eq!(strip_think("<think>plan…</think>\n{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_think("a<think>x</think>b<think>unclosed"), "ab");
        assert_eq!(strip_think("plain"), "plain");
    }
}
