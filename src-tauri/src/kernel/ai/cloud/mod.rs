//! Claude or Gemini in place of the Mac's text model, when the owner chooses one (D-107). One choice
//! for the whole app: "On this Mac" (the default) sends nothing anywhere; Claude or Gemini get every
//! text job but Live translation, which stays on this Mac. Audio never leaves: transcription, voices
//! and the Vietnamese reading run here in every mode.
//!
//! Only this folder may reach `api.anthropic.com` and `generativelanguage.googleapis.com` (CLAUDE.md
//! rule 3, `scripts/check-localhost-only.sh`). The keys live in `cloud-keys.json` beside the library,
//! owner-only (0600), never in a database, a backup, a log or `ai_log` — like the calendar links
//! (D-104), and not the Keychain while the app is ad-hoc signed.

pub mod claude;
pub mod gemini;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::AppError;
use crate::kernel::ai::ollama::Streamed;
use crate::kernel::hub::Hub;

/// Where the text jobs run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Local,
    Claude,
    Gemini,
}

impl Provider {
    fn parse(text: &str) -> Self {
        match text {
            "claude" => Self::Claude,
            "gemini" => Self::Gemini,
            _ => Self::Local,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Local => "this Mac",
            Self::Claude => "Claude",
            Self::Gemini => "Gemini",
        }
    }
}

/// App settings (registry) holding the choice.
pub const PROVIDER_SETTING: &str = "ai_provider";
pub const CLAUDE_MODEL_SETTING: &str = "claude_model";

/// The Claude models offered, one for everything (D-107: nothing newer or pricier).
pub const CLAUDE_MODELS: [&str; 3] = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];
pub const GEMINI_MODEL: &str = "gemini-3.8-flash";

/// The choice, loaded at launch and changed by `choose`.
static MODE: std::sync::RwLock<(Option<Provider>, String)> = std::sync::RwLock::new((None, String::new()));

fn mode() -> (Provider, String) {
    let mode = MODE.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let claude = if CLAUDE_MODELS.contains(&mode.1.as_str()) { mode.1.clone() } else { CLAUDE_MODELS[0].to_owned() };
    (mode.0.unwrap_or(Provider::Local), claude)
}

/// At launch: the stored choice.
pub fn load(provider: Option<&str>, claude_model: Option<&str>) {
    *MODE.write().unwrap_or_else(std::sync::PoisonError::into_inner) =
        (Some(Provider::parse(provider.unwrap_or_default())), claude_model.unwrap_or_default().to_owned());
}

/// The cloud model every text job uses, None on this Mac.
pub fn text_model() -> Option<String> {
    match mode() {
        (Provider::Local, _) => None,
        (Provider::Claude, model) => Some(model),
        (Provider::Gemini, _) => Some(GEMINI_MODEL.to_owned()),
    }
}

/// "Claude Opus 5.5", "Gemini 3.8 Flash"; a local model's name as it is.
pub fn label(model: &str) -> String {
    let Some(rest) = model.strip_prefix("claude-").or_else(|| model.strip_prefix("gemini-")) else {
        return model.to_owned();
    };
    let mut words: Vec<String> = Vec::new();
    for part in rest.split('-') {
        // "opus-5-5" → "Opus 5.5": a digit after a digit is its decimal.
        match words.last_mut() {
            Some(last) if part.chars().all(|c| c.is_ascii_digit()) && last.chars().all(|c| c.is_ascii_digit() || c == '.') => {
                last.push('.');
                last.push_str(part);
            }
            _ => words.push(capitalised(part)),
        }
    }
    let brand = if model.starts_with("claude-") { "Claude" } else { "Gemini" };
    format!("{brand} {}", words.join(" "))
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Whether the model reads a whole meeting in one call (Claude Opus and Sonnet, Gemini Flash), or
/// in windows as the Mac's model and Claude Haiku do (D-107).
pub fn reads_whole(model: &str) -> bool {
    model.starts_with("gemini-") || model.starts_with("claude-") && !model.starts_with("claude-haiku")
}

/// A text session's cloud model and key.
pub struct Target {
    pub provider: Provider,
    pub model: String,
    key: String,
    /// Gemini's thought signatures for the function calls of this session, sent back with them.
    signatures: std::sync::Mutex<Vec<(String, String)>>,
    /// Claude's replies that called tools, their blocks as received (thinking included): sent back
    /// unchanged with the results, as the API asks.
    replies: std::sync::Mutex<Vec<(String, serde_json::Value)>>,
}

impl Target {
    /// For the comparison runs: `model` with the key kept in a `cloud-keys.json` (D-107).
    #[cfg(test)]
    pub fn for_eval(model: &str, keys: &Path) -> Result<Self> {
        let provider = if model.starts_with("gemini-") { Provider::Gemini } else { Provider::Claude };
        let key = read_keys(keys.parent().unwrap_or(keys))?.remove(provider.as_str()).ok_or_else(|| anyhow::anyhow!("no key for that provider in the keys file"))?;
        Ok(Target { provider, model: model.to_owned(), key, signatures: Default::default(), replies: Default::default() })
    }
}

/// The cloud target a new text session uses: None on this Mac. A cloud choice without its key fails
/// rather than falling back to the Mac.
pub fn target(hub: &Hub) -> Result<Option<Target>> {
    let (provider, claude) = mode();
    let model = match provider {
        Provider::Local => return Ok(None),
        Provider::Claude => claude,
        Provider::Gemini => GEMINI_MODEL.to_owned(),
    };
    let Some(key) = key(hub.root(), provider)? else {
        bail!(AppError::new(
            "cloud_key_missing",
            format!("{} has no API key — add it in Settings → Models, or choose “On this Mac”", provider.name())
        ));
    };
    Ok(Some(Target { provider, model, key, signatures: Default::default(), replies: Default::default() }))
}

/// One call to the cloud model: `messages` in Ollama's chat shape (system, user, assistant with its
/// tool calls, tool results), `tools` in Ollama's (function) shape, `effort` low … high, `schema` the
/// JSON the answer must follow. `on_token` gets a running count of what streamed in.
pub async fn call(
    target: &Target,
    messages: &serde_json::Value,
    tools: Option<&serde_json::Value>,
    effort: &str,
    max_tokens: u32,
    schema: Option<&serde_json::Value>,
    on_token: &mut (dyn FnMut(u32) + Send),
) -> Result<Streamed> {
    match target.provider {
        Provider::Claude => {
            let known = target.replies.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            let (out, reply) = claude::call(&target.model, &target.key, messages, tools, effort, max_tokens, schema, &known, on_token).await?;
            target.replies.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(reply);
            Ok(out)
        }
        Provider::Gemini => {
            let known = target.signatures.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            let (out, signed) = gemini::call(&target.model, &target.key, messages, tools, effort, max_tokens, schema, &known, on_token).await?;
            target.signatures.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(signed);
            Ok(out)
        }
        Provider::Local => bail!("not a cloud provider"),
    }
}

// ---- the choice, for Settings → Models ----

#[derive(Debug, Clone, Serialize, Type)]
pub struct CloudSettings {
    pub provider: Provider,
    pub claude_model: String,
    pub has_claude_key: bool,
    pub has_gemini_key: bool,
}

pub fn settings(hub: &Hub) -> Result<CloudSettings> {
    let (provider, claude_model) = mode();
    let keys = read_keys(hub.root())?;
    Ok(CloudSettings {
        provider,
        claude_model,
        has_claude_key: keys.contains_key(Provider::Claude.as_str()),
        has_gemini_key: keys.contains_key(Provider::Gemini.as_str()),
    })
}

/// Checks `key` with the provider (a free call that needs a valid key) and keeps it; an empty key
/// removes the provider's, and the app goes back to this Mac if that provider was in use.
pub async fn save_key(hub: &Hub, provider: Provider, key: &str) -> Result<CloudSettings> {
    let key = key.trim();
    if provider == Provider::Local {
        bail!(AppError::invalid("This Mac needs no key"));
    }
    if key.is_empty() {
        drop_key(hub.root(), provider)?;
        if mode().0 == provider {
            choose(hub, Provider::Local, None).await?;
        }
        return settings(hub);
    }
    if key.len() > 300 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!(AppError::invalid("That doesn't look like an API key"));
    }
    match provider {
        Provider::Claude => claude::check_key(key, &mode().1).await?,
        Provider::Gemini => gemini::check_key(key, GEMINI_MODEL).await?,
        Provider::Local => {}
    }
    keep_key(hub.root(), provider, key)?;
    settings(hub)
}

/// The owner's choice, from the next text job on (a job already running finishes where it began).
pub async fn choose(hub: &Hub, provider: Provider, claude_model: Option<&str>) -> Result<CloudSettings> {
    if let Some(model) = claude_model.filter(|m| !m.is_empty()) {
        if !CLAUDE_MODELS.contains(&model) {
            bail!(AppError::invalid("That isn't one of the Claude models offered"));
        }
        hub.set_app_setting(CLAUDE_MODEL_SETTING, model).await?;
        MODE.write().unwrap_or_else(std::sync::PoisonError::into_inner).1 = model.to_owned();
    }
    if provider != Provider::Local && key(hub.root(), provider)?.is_none() {
        bail!(AppError::invalid(format!("Add a {} API key first", provider.name())));
    }
    hub.set_app_setting(PROVIDER_SETTING, provider.as_str()).await?;
    MODE.write().unwrap_or_else(std::sync::PoisonError::into_inner).0 = Some(provider);
    tracing::info!("text jobs now run on {}", provider.name());
    settings(hub)
}

// ---- the keys file ----

const KEYS_FILE: &str = "cloud-keys.json";

fn keys_path(root: &Path) -> PathBuf {
    root.join(KEYS_FILE)
}

fn read_keys(root: &Path) -> Result<HashMap<String, String>> {
    crate::kernel::owner_file::read(&keys_path(root))
}

fn key(root: &Path, provider: Provider) -> Result<Option<String>> {
    Ok(read_keys(root)?.remove(provider.as_str()))
}

fn keep_key(root: &Path, provider: Provider, key: &str) -> Result<()> {
    crate::kernel::owner_file::put(&keys_path(root), provider.as_str(), key)
}

fn drop_key(root: &Path, provider: Provider) -> Result<()> {
    crate::kernel::owner_file::remove(&keys_path(root), provider.as_str())
}

// ---- shared by both providers ----

/// The system text of Ollama-shaped messages (all system messages, in order).
fn system_text(messages: &serde_json::Value) -> String {
    messages
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["role"] == "system")
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// A tool call's arguments as an object (Ollama may give them as a JSON string).
fn arguments(call: &serde_json::Value) -> serde_json::Value {
    match &call["function"]["arguments"] {
        serde_json::Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| serde_json::json!({})),
        serde_json::Value::Object(_) => call["function"]["arguments"].clone(),
        _ => serde_json::json!({}),
    }
}

/// What identifies a model's function call, to find what was kept of it.
fn call_key(name: &str, args: &serde_json::Value) -> String {
    format!("{name}\0{args}")
}

/// The first kept entry for `key` not used yet in this request: the history's calls meet what was
/// kept of them in order, so the same call made twice gets its own.
fn first_unused<'a, T>(kept: &'a [(String, T)], used: &mut Vec<bool>, key: &str) -> Option<&'a T> {
    used.resize(kept.len(), false);
    let i = (0..kept.len()).find(|&i| !used[i] && kept[i].0 == key)?;
    used[i] = true;
    Some(&kept[i].1)
}

/// Room for an answer: a cloud model's thinking counts against it, and its context is large, so the
/// local caps (sized for a 32k context) become a floor.
fn room(max_tokens: u32) -> u32 {
    max_tokens.max(32_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_read_as_names() {
        assert_eq!(label("claude-opus-5-5"), "Claude Opus 5.5");
        assert_eq!(label("claude-haiku-5-5"), "Claude Haiku 5.5");
        assert_eq!(label("gemini-3.8-flash"), "Gemini 3.8 Flash");
        assert_eq!(label("qwen3.5:4b"), "qwen3.5:4b");
    }

    #[test]
    fn who_reads_a_whole_meeting() {
        assert!(reads_whole("claude-opus-5-5"));
        assert!(reads_whole("claude-sonnet-5-5"));
        assert!(reads_whole("gemini-3.8-flash"));
        assert!(!reads_whole("claude-haiku-5-5"));
        assert!(!reads_whole("qwen3.5:4b"));
    }

    #[test]
    fn keys_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("nd-keys-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        keep_key(&dir, Provider::Claude, "sk-test").unwrap();
        assert_eq!(key(&dir, Provider::Claude).unwrap().as_deref(), Some("sk-test"));
        assert_eq!(key(&dir, Provider::Gemini).unwrap(), None);
        let mode = std::fs::metadata(keys_path(&dir)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop_key(&dir, Provider::Claude).unwrap();
        assert_eq!(key(&dir, Provider::Claude).unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A live check of a provider (D-107), on made-up words only: `NEWDAWN_EVAL_CLOUD=<model>
    /// NEWDAWN_EVAL_KEYS=<the dev app's cloud-keys.json> cargo test cloud_live -- --ignored --nocapture`.
    /// The key test, an answer in a schema, and a tool chat over two rounds (its thinking sent back).
    #[test]
    #[ignore]
    fn cloud_live() {
        use serde_json::{Value, json};
        let model = std::env::var("NEWDAWN_EVAL_CLOUD").expect("set NEWDAWN_EVAL_CLOUD");
        let keys = PathBuf::from(std::env::var("NEWDAWN_EVAL_KEYS").expect("set NEWDAWN_EVAL_KEYS"));
        let target = Target::for_eval(&model, &keys).unwrap();
        tauri::async_runtime::block_on(async {
            match target.provider {
                Provider::Claude => claude::check_key(&target.key, &model).await.unwrap(),
                Provider::Gemini => gemini::check_key(&target.key, &model).await.unwrap(),
                Provider::Local => {}
            }
            eprintln!("key: accepted");
            let mut ticks = |_| {};
            let schema = json!({ "type": "object", "properties": { "colour": { "type": "string" } }, "required": ["colour"], "additionalProperties": false });
            let messages = json!([{ "role": "system", "content": "Answer in JSON." }, { "role": "user", "content": "What colour is a ripe banana?" }]);
            let out = call(&target, &messages, None, "low", 2000, Some(&schema), &mut ticks).await.unwrap();
            let answer: Value = serde_json::from_str(&out.content).unwrap();
            eprintln!("schema: {answer} ({} in, {} out)", out.prompt_tokens, out.output_tokens);
            let tools = json!([{ "type": "function", "function": {
                "name": "room_temperature", "description": "The temperature in a meeting room, in °C.",
                "parameters": { "type": "object", "properties": { "room": { "type": "string" } }, "required": ["room"] } } }]);
            let mut chat = vec![json!({ "role": "user", "content": "Is meeting room B warmer than room C? Look each up with the tool, one call per room, then answer in one sentence." })];
            for round in 1..=5 {
                let out = call(&target, &Value::Array(chat.clone()), Some(&tools), "medium", 4000, None, &mut ticks).await.unwrap();
                if out.tool_calls.is_empty() {
                    eprintln!("round {round}: {}", out.content);
                    assert!(round > 1, "it answered without the tool");
                    return;
                }
                eprintln!("round {round}: {} tool call(s)", out.tool_calls.len());
                let calls: Vec<Value> = out.tool_calls.iter().map(|c| json!({ "function": { "name": c.name, "arguments": c.arguments } })).collect();
                chat.push(json!({ "role": "assistant", "content": out.content, "tool_calls": calls }));
                for c in &out.tool_calls {
                    let celsius = if c.arguments["room"].as_str().unwrap_or_default().contains('B') { 23 } else { 21 };
                    chat.push(json!({ "role": "tool", "content": format!("{{\"celsius\":{celsius}}}"), "tool_name": c.name }));
                }
            }
            panic!("no answer after 5 rounds");
        });
    }
}
