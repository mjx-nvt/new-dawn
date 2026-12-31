//! Gemini 3.8 Flash through its REST API (no official Rust SDK; the app's `reqwest`, D-107).
//! Streamed (`streamGenerateContent`, server-sent events), thinking at a level, the answer's JSON
//! schema enforced when one is given, no temperature (Gemini 3 ignores it). A rate limit or a busy
//! moment is retried after the wait Gemini asks for.

use std::time::Duration;

use anyhow::{Result, bail};
use futures_util::StreamExt;
use serde_json::{Value, json};

use super::{arguments, call_key, first_unused, room, system_text};
use crate::error::AppError;
use crate::kernel::ai::ollama::{Streamed, ToolCall};

const API: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// Its output limit (thinking included).
const MAX_OUTPUT: u32 = 65_536;
/// Tries for a rate limit or a busy server before the job stops.
const TRIES: u32 = 4;
/// Gemini's documented stand-in for a function call whose signature wasn't kept.
const NO_SIGNATURE: &str = "skip_thought_signature_validator";

fn client() -> Result<reqwest::Client> {
    // No redirects: the key header and the meeting would follow one to another host.
    Ok(reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        // On a busy day Flash sends its first byte after 3–5 minutes (its thought summaries come
        // only seconds before the answer): ten minutes without one, then the owner hears why.
        .read_timeout(Duration::from_secs(10 * 60))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .build()?)
}

/// Flash's thinking levels are low, medium and high.
fn level(effort: &str) -> &'static str {
    match effort {
        "low" => "low",
        "medium" => "medium",
        _ => "high",
    }
}

/// The `generateContent` body for these Ollama-shaped messages and tools. `signed`: the thought
/// signatures of this session's earlier function calls.
pub fn body(messages: &Value, tools: Option<&Value>, effort: &str, max_tokens: u32, schema: Option<&Value>, signed: &[(String, String)]) -> Value {
    let mut contents: Vec<Value> = Vec::new();
    let mut used = Vec::new();
    for m in messages.as_array().into_iter().flatten() {
        let text = m["content"].as_str().unwrap_or_default();
        match m["role"].as_str().unwrap_or_default() {
            "user" => contents.push(json!({ "role": "user", "parts": [{ "text": text }] })),
            "assistant" => {
                let mut parts = Vec::new();
                if !text.trim().is_empty() {
                    parts.push(json!({ "text": text }));
                }
                for call in m["tool_calls"].as_array().into_iter().flatten() {
                    let (name, args) = (call["function"]["name"].as_str().unwrap_or_default(), arguments(call));
                    let key = call_key(name, &args);
                    let signature = first_unused(signed, &mut used, &key).map_or(NO_SIGNATURE, String::as_str);
                    parts.push(json!({ "functionCall": { "name": name, "args": args }, "thoughtSignature": signature }));
                }
                if !parts.is_empty() {
                    contents.push(json!({ "role": "model", "parts": parts }));
                }
            }
            "tool" => {
                let part = json!({ "functionResponse": { "name": m["tool_name"].as_str().unwrap_or("lookup"), "response": { "result": text } } });
                // The results of one turn's calls go back together.
                match contents.last_mut() {
                    Some(last) if last["role"] == "user" && last["parts"][0].get("functionResponse").is_some() => {
                        last["parts"].as_array_mut().into_iter().for_each(|p| p.push(part.clone()));
                    }
                    _ => contents.push(json!({ "role": "user", "parts": [part] })),
                }
            }
            _ => {}
        }
    }
    let mut config = json!({
        "maxOutputTokens": room(max_tokens).min(MAX_OUTPUT),
        "thinkingConfig": { "thinkingLevel": level(effort) },
    });
    if let Some(schema) = schema {
        config["responseMimeType"] = json!("application/json");
        config["responseJsonSchema"] = schema.clone();
    }
    let mut body = json!({ "contents": contents, "generationConfig": config });
    let system = system_text(messages);
    if !system.is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }
    if let Some(tools) = tools.and_then(Value::as_array).filter(|t| !t.is_empty()) {
        let declarations: Vec<Value> = tools
            .iter()
            .map(|t| {
                let f = &t["function"];
                json!({ "name": f["name"], "description": f["description"], "parametersJsonSchema": f["parameters"] })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": declarations }]);
    }
    body
}

/// What the stream gave so far.
#[derive(Default)]
struct Reply {
    content: String,
    tool_calls: Vec<ToolCall>,
    signed: Vec<(String, String)>,
    prompt_tokens: u32,
    output_tokens: u32,
    finish: String,
    blocked: bool,
}

/// One streamed chunk (a `GenerateContentResponse`) into the reply.
fn take(chunk: &Value, reply: &mut Reply) {
    if chunk["promptFeedback"]["blockReason"].is_string() {
        reply.blocked = true;
    }
    let candidate = &chunk["candidates"][0];
    for part in candidate["content"]["parts"].as_array().into_iter().flatten() {
        if part["thought"] == true {
            continue;
        }
        if let Some(text) = part["text"].as_str() {
            reply.content.push_str(text);
        }
        if let Some(call) = part.get("functionCall") {
            let name = call["name"].as_str().unwrap_or_default().to_owned();
            let args = if call["args"].is_object() { call["args"].clone() } else { json!({}) };
            if let Some(signature) = part["thoughtSignature"].as_str() {
                reply.signed.push((call_key(&name, &args), signature.to_owned()));
            }
            reply.tool_calls.push(ToolCall { name, arguments: args });
        }
    }
    if let Some(finish) = candidate["finishReason"].as_str() {
        reply.finish = finish.to_owned();
    }
    let usage = &chunk["usageMetadata"];
    if usage.is_object() {
        let count = |k: &str| usage[k].as_u64().unwrap_or(0) as u32;
        reply.prompt_tokens = count("promptTokenCount");
        reply.output_tokens = count("candidatesTokenCount") + count("thoughtsTokenCount");
    }
}

/// One streamed call; with the thought signatures of the function calls it made.
#[allow(clippy::too_many_arguments)]
pub async fn call(
    model: &str,
    key: &str,
    messages: &Value,
    tools: Option<&Value>,
    effort: &str,
    max_tokens: u32,
    schema: Option<&Value>,
    signed: &[(String, String)],
    on_token: &mut (dyn FnMut(u32) + Send),
) -> Result<(Streamed, Vec<(String, String)>)> {
    let body = body(messages, tools, effort, max_tokens, schema, signed);
    let client = client()?;
    let mut tries = 0;
    let mut reply = loop {
        tries += 1;
        let response = client
            .post(format!("{API}/{model}:streamGenerateContent?alt=sse"))
            .header("x-goog-api-key", key)
            .json(&body)
            .send()
            .await
            .map_err(offline)?;
        let status = response.status();
        let (code, wait, text) = if status.is_success() {
            match read(response, on_token).await? {
                Ok(reply) => break reply,
                // Busy also comes as the stream's first event.
                Err(text) => (error_code(&text), None, text),
            }
        } else {
            let wait = retry_after(&response);
            (status.as_u16(), wait, response.text().await.unwrap_or_default())
        };
        // A day's quota used up doesn't come back in a minute: no waiting for it.
        let retry = (code == 429 && !per_day(&text)) || (500..600).contains(&code);
        if retry && tries < TRIES {
            let wait = wait.or_else(|| asked_wait(&text)).unwrap_or(Duration::from_secs(5 << tries)).min(Duration::from_secs(90));
            tracing::info!("Gemini answered {code}; trying again in {} s", wait.as_secs());
            tokio::time::sleep(wait).await;
            continue;
        }
        return Err(failure(code, &text));
    };
    match reply.finish.as_str() {
        "MAX_TOKENS" => bail!(AppError::new("output_truncated", "The answer hit its length limit before finishing")),
        "SAFETY" | "PROHIBITED_CONTENT" | "RECITATION" | "BLOCKLIST" | "SPII" => reply.blocked = true,
        _ => {}
    }
    if reply.blocked {
        bail!(AppError::new("cloud_refused", "Gemini declined to answer this one"));
    }
    let out = Streamed { content: reply.content.trim().to_owned(), tool_calls: reply.tool_calls, prompt_tokens: reply.prompt_tokens, output_tokens: reply.output_tokens };
    Ok((out, reply.signed))
}

/// The streamed reply; `Err(the error event)` when the stream opens with one (nothing came yet, so
/// it can be asked again).
async fn read(response: reqwest::Response, on_token: &mut (dyn FnMut(u32) + Send)) -> Result<std::result::Result<Reply, String>> {
    let mut stream = response.bytes_stream();
    let (mut buffer, mut reply, mut events) = (Vec::new(), Reply::default(), 0u32);
    while let Some(bytes) = stream.next().await {
        buffer.extend_from_slice(&bytes.map_err(offline)?);
        while let Some(newline) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=newline).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else {
                continue;
            };
            let chunk: Value = serde_json::from_str(data.trim()).map_err(|e| anyhow::anyhow!("reading Gemini's reply: {e}"))?;
            if chunk.get("error").is_some() {
                let text = chunk.to_string();
                if events == 0 {
                    return Ok(Err(text));
                }
                return Err(failure(error_code(&text), &text));
            }
            take(&chunk, &mut reply);
            events += 1;
            on_token(events);
        }
    }
    Ok(Ok(reply))
}

/// The HTTP code an error body carries (`{"error": {"code": 503, …}}`), 0 without one.
fn error_code(body: &str) -> u16 {
    serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["code"].as_u64()).map_or(0, |c| c as u16)
}

/// The day's requests are used up (the free tier's 20 a day on Flash), not the minute's.
fn per_day(body: &str) -> bool {
    body.contains("PerDay") || body.to_lowercase().contains("per day")
}

/// A free call that needs a working key: the model's card.
pub async fn check_key(key: &str, model: &str) -> Result<()> {
    // A model's details come at once: no ten-minute wait behind Settings' Check.
    let response = client()?.get(format!("{API}/{model}")).header("x-goog-api-key", key).timeout(Duration::from_secs(30)).send().await.map_err(offline)?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    let text = response.text().await.unwrap_or_default();
    Err(failure(status.as_u16(), &text))
}

fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let secs = response.headers().get("retry-after")?.to_str().ok()?.trim().parse::<u64>().ok()?;
    Some(Duration::from_secs(secs))
}

/// The wait an error body asks for (`RetryInfo`'s `retryDelay`, such as "13s").
fn asked_wait(body: &str) -> Option<Duration> {
    let value: Value = serde_json::from_str(body).ok()?;
    let delay = value["error"]["details"].as_array()?.iter().find_map(|d| d["retryDelay"].as_str())?;
    let secs: f64 = delay.trim_end_matches('s').parse().ok()?;
    Some(Duration::from_secs_f64(secs.max(1.0)))
}

fn offline(err: reqwest::Error) -> anyhow::Error {
    if err.is_timeout() && !err.is_connect() {
        AppError::new("cloud_busy", "Gemini didn't answer in time — try again").into()
    } else {
        AppError::new("cloud_offline", "Can't reach Gemini — check the internet connection").into()
    }
}

/// Gemini's failure in words the owner can act on; its own reason otherwise.
fn failure(status: u16, body: &str) -> anyhow::Error {
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let error = &value["error"];
    let said = error["message"].as_str().unwrap_or(body).trim().to_owned();
    let bad_key = matches!(status, 401 | 403)
        || error["details"].as_array().into_iter().flatten().any(|d| d["reason"] == "API_KEY_INVALID")
        || error["code"] == "authentication";
    let (code, message) = if bad_key {
        ("cloud_key", "Gemini didn't accept the API key — check it in Settings → Models".to_owned())
    } else if status == 429 && per_day(body) {
        // Its wait runs to Google's midnight (Pacific time).
        let when = asked_wait(body).filter(|w| w.as_secs() >= 3600).map_or("tomorrow".to_owned(), |w| format!("in about {} h", w.as_secs().div_ceil(3600)));
        ("cloud_quota", format!("Gemini's daily limit for this key is used up — it comes back {when}. To go on now, choose “On this Mac” in Settings → Models."))
    } else if status == 429 {
        ("cloud_busy", format!("Gemini's limit was reached — try again later. ({said})"))
    } else if status >= 500 {
        ("cloud_busy", format!("Gemini is overloaded right now — try again in a few minutes. ({said})"))
    } else {
        ("cloud_error", format!("Gemini: {said}"))
    };
    AppError::new(code, message).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_chat_becomes_geminis_contents() {
        let messages = json!([
            { "role": "system", "content": "Be brief." },
            { "role": "user", "content": "How many deals?" },
            { "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "count_records", "arguments": { "object": "deal" } } }] },
            { "role": "tool", "content": "{\"count\":3}", "tool_name": "count_records" },
        ]);
        let tools = json!([{ "type": "function", "function": { "name": "count_records", "description": "Count.", "parameters": { "type": "object" } } }]);
        let signed = vec![(call_key("count_records", &json!({ "object": "deal" })), "sig-1".to_owned())];
        let b = body(&messages, Some(&tools), "low", 900, None, &signed);
        assert_eq!(b["systemInstruction"]["parts"][0]["text"], "Be brief.");
        assert_eq!(b["generationConfig"]["maxOutputTokens"], 32_000);
        assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "low");
        assert!(b["generationConfig"].get("temperature").is_none());
        let contents = b["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[1]["parts"][0]["thoughtSignature"], "sig-1");
        assert_eq!(contents[2]["parts"][0]["functionResponse"]["name"], "count_records");
        assert_eq!(b["tools"][0]["functionDeclarations"][0]["name"], "count_records");
    }

    #[test]
    fn streamed_chunks_make_one_reply() {
        let mut reply = Reply::default();
        take(&json!({ "candidates": [{ "content": { "parts": [{ "text": "thinking…", "thought": true }, { "text": "{\"a\":" }] } }] }), &mut reply);
        take(
            &json!({
                "candidates": [{ "content": { "parts": [{ "text": "1}" }, { "functionCall": { "name": "open_record", "args": { "id": "x" } }, "thoughtSignature": "s" }] }, "finishReason": "STOP" }],
                "usageMetadata": { "promptTokenCount": 50, "candidatesTokenCount": 8, "thoughtsTokenCount": 12 }
            }),
            &mut reply,
        );
        assert_eq!(reply.content, "{\"a\":1}");
        assert_eq!(reply.tool_calls[0].name, "open_record");
        assert_eq!(reply.signed.len(), 1);
        assert_eq!((reply.prompt_tokens, reply.output_tokens), (50, 20));
        assert_eq!(reply.finish, "STOP");
    }

    #[test]
    fn errors_read_in_words() {
        let bad = failure(400, r#"{"error":{"code":400,"message":"API key not valid.","status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#);
        assert!(bad.downcast_ref::<AppError>().is_some_and(|e| e.code == "cloud_key"));
        let busy = failure(429, r#"{"error":{"code":429,"message":"Quota exceeded","details":[{"retryDelay":"13s"}]}}"#);
        assert!(busy.downcast_ref::<AppError>().is_some_and(|e| e.code == "cloud_busy"));
        assert_eq!(asked_wait(r#"{"error":{"details":[{"retryDelay":"13s"}]}}"#), Some(Duration::from_secs(13)));
        // The free tier's day, as Gemini words it: no retry, and when it comes back.
        let day = r#"{"error":{"code":429,"message":"Quota exceeded for metric: generate_content_free_tier_requests, limit: 20, model: gemini-3.8-flash, description: Generate content requests per day limit exceeded on Free Tier.","details":[{"retryDelay":"76300s"}]}}"#;
        assert!(per_day(day));
        let day = failure(429, day);
        let day = day.downcast_ref::<AppError>().unwrap();
        assert_eq!(day.code, "cloud_quota");
        assert!(day.message.contains("in about 22 h"));
        assert!(!per_day(r#"{"error":{"code":429,"message":"Quota exceeded","details":[{"retryDelay":"13s"}]}}"#));
        // Busy as the stream's first event is asked again; its code is read from the event.
        assert_eq!(error_code(r#"{"error":{"code":503,"message":"This model is currently experiencing high demand.","status":"UNAVAILABLE"}}"#), 503);
    }
}
