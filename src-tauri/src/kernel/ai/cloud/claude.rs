//! Claude through the official SDK (`anthropic`, D-107). The request is built as the API's JSON from
//! the app's Ollama-shaped messages, then read into the SDK's params: streamed, adaptive thinking
//! with its effort set (Opus 5.5 defaults to medium), no temperature (the API refuses it), and the
//! server-side refusal fallback on Opus and Sonnet (Haiku has none).

use anyhow::Result;
use serde_json::{Value, json};

use super::{arguments, call_key, first_unused, room, system_text};
use crate::error::AppError;
use crate::kernel::ai::ollama::{Streamed, ToolCall};

const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

fn client(key: &str) -> Result<anthropic::Client> {
    // The SDK retries a rate limit after the wait Claude asks for, and an overloaded moment.
    Ok(anthropic::Client::builder().api_key(key).max_retries(4).build()?)
}

/// The Messages API body for these Ollama-shaped messages and tools. `replies`: this session's
/// earlier replies that called tools, sent back as received (their thinking with them).
#[allow(clippy::too_many_arguments)]
pub fn body(model: &str, messages: &Value, tools: Option<&Value>, effort: &str, max_tokens: u32, schema: Option<&Value>, replies: &[(String, Value)]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    // The ids of the last assistant turn's tool calls not answered yet, in order.
    let mut pending: std::collections::VecDeque<String> = Default::default();
    let (mut calls, mut used) = (0, Vec::new());
    for m in messages.as_array().into_iter().flatten() {
        let text = m["content"].as_str().unwrap_or_default();
        let role = m["role"].as_str().unwrap_or_default();
        if role == "user" || role == "assistant" {
            // A call left without its result (a turn that failed half-way) is answered as not run:
            // Claude refuses a history where a tool use has no result.
            for id in pending.drain(..) {
                push_block(&mut out, json!({ "type": "tool_result", "tool_use_id": id, "content": "Not run.", "is_error": true }));
            }
        }
        match role {
            "user" => match out.last_mut() {
                Some(last) if last["role"] == "user" && last["content"].is_array() => {
                    last["content"].as_array_mut().into_iter().for_each(|c| c.push(json!({ "type": "text", "text": text })));
                }
                _ => out.push(json!({ "role": "user", "content": text })),
            },
            "assistant" => {
                let asked = m["tool_calls"].as_array().cloned().unwrap_or_default();
                let key: String = asked.iter().map(|c| call_key(c["function"]["name"].as_str().unwrap_or_default(), &arguments(c))).collect();
                // This session's own reply: as Claude wrote it.
                if let Some(blocks) = (!key.is_empty()).then(|| first_unused(replies, &mut used, &key)).flatten() {
                    let ids = blocks.as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use");
                    pending.extend(ids.filter_map(|b| b["id"].as_str().map(str::to_owned)));
                    out.push(json!({ "role": "assistant", "content": blocks }));
                    continue;
                }
                let mut blocks = Vec::new();
                if !text.trim().is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                for call in &asked {
                    calls += 1;
                    let id = format!("toolu_nd{calls:04}");
                    blocks.push(json!({ "type": "tool_use", "id": id, "name": call["function"]["name"], "input": arguments(call) }));
                    pending.push_back(id);
                }
                if !blocks.is_empty() {
                    out.push(json!({ "role": "assistant", "content": blocks }));
                }
            }
            "tool" => push_block(
                &mut out,
                match pending.pop_front() {
                    Some(id) => json!({ "type": "tool_result", "tool_use_id": id, "content": text }),
                    // A result whose call isn't in the history: as words.
                    None => json!({ "type": "text", "text": format!("Result of {}: {text}", m["tool_name"].as_str().unwrap_or("a lookup")) }),
                },
            ),
            _ => {}
        }
    }
    let mut output_config = json!({ "effort": effort });
    if let Some(schema) = schema {
        output_config["format"] = json!({ "type": "json_schema", "schema": schema });
    }
    let mut body = json!({
        "model": model,
        "max_tokens": room(max_tokens),
        "messages": out,
        "thinking": { "type": "adaptive" },
        "output_config": output_config,
    });
    let system = system_text(messages);
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if let Some(tools) = tools.and_then(Value::as_array).filter(|t| !t.is_empty()) {
        body["tools"] = Value::Array(
            tools
                .iter()
                .map(|t| {
                    let f = &t["function"];
                    json!({ "name": f["name"], "description": f["description"], "input_schema": f["parameters"] })
                })
                .collect(),
        );
    }
    if !model.starts_with("claude-haiku") {
        body["fallbacks"] = json!("default");
    }
    body
}

/// A block into the user message the results of one turn share.
fn push_block(out: &mut Vec<Value>, block: Value) {
    match out.last_mut() {
        Some(Value::Object(last)) if last["role"] == "user" && last["content"].is_array() => {
            if let Some(Value::Array(content)) = last.get_mut("content") {
                content.push(block);
            }
        }
        _ => out.push(json!({ "role": "user", "content": [block] })),
    }
}

/// One streamed call; with the reply to keep when it called tools.
#[allow(clippy::too_many_arguments)]
pub async fn call(
    model: &str,
    key: &str,
    messages: &Value,
    tools: Option<&Value>,
    effort: &str,
    max_tokens: u32,
    schema: Option<&Value>,
    replies: &[(String, Value)],
    on_token: &mut (dyn FnMut(u32) + Send),
) -> Result<(Streamed, Option<(String, Value)>)> {
    let body = body(model, messages, tools, effort, max_tokens, schema, replies);
    let fallback = body.get("fallbacks").is_some();
    let mut params: anthropic::types::beta::messages::MessageCreateParams = serde_json::from_value(body)?;
    if fallback {
        params = params.add_beta(FALLBACK_BETA);
    }
    let client = client(key)?;
    let mut stream = client.beta().messages().create_stream(params).accumulate().await.map_err(|e| error(e.into()))?;
    let mut events = 0u32;
    while stream.try_next().await.map_err(|e| error(e.into()))?.is_some() {
        events += 1;
        on_token(events);
    }
    let message = serde_json::to_value(stream.final_message().await.map_err(|e| error(e.into()))?)?;
    Ok((read(&message)?, kept(&message)))
}

/// The answer's blocks: what a refusing model wrote before a fallback block isn't the answer.
fn answer(message: &Value) -> &[Value] {
    let blocks = message["content"].as_array().map_or(&[][..], Vec::as_slice);
    let from = blocks.iter().rposition(|b| b["type"] == "fallback").map_or(0, |i| i + 1);
    &blocks[from..]
}

/// A reply that called tools, kept whole under its calls: the API wants its thinking back, unchanged,
/// with the results.
fn kept(message: &Value) -> Option<(String, Value)> {
    let blocks = answer(message);
    let key: String = blocks.iter().filter(|b| b["type"] == "tool_use").map(|b| call_key(b["name"].as_str().unwrap_or_default(), &b["input"])).collect();
    (!key.is_empty()).then(|| (key, Value::Array(blocks.to_vec())))
}

/// The finished message: its words, its tool calls (those after a refusal's fallback point only),
/// its token counts; a refusal or a cut-off answer is an error.
pub fn read(message: &Value) -> Result<Streamed> {
    match message["stop_reason"].as_str() {
        Some("refusal") => anyhow::bail!(AppError::new("cloud_refused", "Claude declined to answer this one")),
        Some("max_tokens") => anyhow::bail!(AppError::new("output_truncated", "The answer hit its length limit before finishing")),
        _ => {}
    }
    let mut content = String::new();
    let mut tool_calls = Vec::new();
    for b in answer(message) {
        match b["type"].as_str() {
            Some("text") => content.push_str(b["text"].as_str().unwrap_or_default()),
            Some("tool_use") => tool_calls.push(ToolCall { name: b["name"].as_str().unwrap_or_default().to_owned(), arguments: b["input"].clone() }),
            _ => {}
        }
    }
    let usage = &message["usage"];
    let count = |k: &str| usage[k].as_u64().unwrap_or(0) as u32;
    Ok(Streamed {
        content: content.trim().to_owned(),
        tool_calls,
        prompt_tokens: count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens"),
        output_tokens: count("output_tokens"),
    })
}

/// A free call that needs a working key: the model's card.
pub async fn check_key(key: &str, model: &str) -> Result<()> {
    client(key)?.models().retrieve(model).await.map_err(|e| error(e.into()))?;
    Ok(())
}

/// Claude's failure in words the owner can act on; the provider's own reason otherwise.
fn error(err: anthropic::Error) -> anyhow::Error {
    use anthropic::ApiErrorKind as Kind;
    let api = match &err {
        anthropic::Error::Api(e) => Some((e.kind(), e.message().unwrap_or_default().to_owned())),
        anthropic::Error::Event(e) => Some((e.kind(), e.message().unwrap_or_default().to_owned())),
        _ => None,
    };
    let (code, message) = match api {
        Some((Kind::Authentication | Kind::PermissionDenied, _)) => {
            ("cloud_key", "Claude didn't accept the API key — check it in Settings → Models".to_owned())
        }
        Some((Kind::RateLimit, said)) => ("cloud_busy", format!("Claude's rate limit was reached — try again in a minute. ({said})")),
        Some((_, said)) if !said.is_empty() => ("cloud_error", format!("Claude: {said}")),
        _ if err.is_timeout() => ("cloud_busy", "Claude didn't answer in time — try again".to_owned()),
        _ if matches!(err, anthropic::Error::Connection(_)) || err.is_connect() => {
            ("cloud_offline", "Can't reach Claude — check the internet connection".to_owned())
        }
        _ => ("cloud_error", format!("Claude: {err}")),
    };
    AppError::new(code, message).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_chat_becomes_claudes_turns() {
        let messages = json!([
            { "role": "system", "content": "Be brief." },
            { "role": "user", "content": "How many deals?" },
            { "role": "assistant", "content": "", "tool_calls": [
                { "function": { "name": "count_records", "arguments": { "object": "deal" } } },
                { "function": { "name": "count_records", "arguments": "{\"object\":\"company\"}" } }
            ] },
            { "role": "tool", "content": "{\"count\":3}", "tool_name": "count_records" },
            { "role": "tool", "content": "{\"count\":5}", "tool_name": "count_records" },
        ]);
        let tools = json!([{ "type": "function", "function": { "name": "count_records", "description": "Count.", "parameters": { "type": "object", "properties": {} } } }]);
        let b = body("claude-opus-5-5", &messages, Some(&tools), "low", 900, None, &[]);
        assert_eq!(b["system"], "Be brief.");
        assert_eq!(b["max_tokens"], 32_000);
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["fallbacks"], "default");
        assert!(b.get("temperature").is_none());
        let turns = b["messages"].as_array().unwrap();
        assert_eq!(turns.len(), 3);
        assert_eq!(turns[1]["content"][1]["input"]["object"], "company");
        let results = turns[2]["content"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["tool_use_id"], turns[1]["content"][0]["id"]);
        assert_eq!(results[1]["tool_use_id"], turns[1]["content"][1]["id"]);
        assert_eq!(b["tools"][0]["input_schema"]["type"], "object");
        // The SDK takes it as its params.
        let _: anthropic::types::beta::messages::MessageCreateParams = serde_json::from_value(b).unwrap();
    }

    #[test]
    fn haiku_has_no_fallback_and_a_schema_goes_in_the_format() {
        let messages = json!([{ "role": "user", "content": "Hi" }]);
        let schema = json!({ "type": "object", "properties": {}, "additionalProperties": false });
        let b = body("claude-haiku-5-5", &messages, None, "high", 64_000, Some(&schema), &[]);
        assert!(b.get("fallbacks").is_none());
        assert_eq!(b["max_tokens"], 64_000);
        assert_eq!(b["output_config"]["effort"], "high");
        assert_eq!(b["output_config"]["format"]["type"], "json_schema");
    }

    #[test]
    fn a_reply_is_read_after_its_fallback_point() {
        let message = json!({
            "stop_reason": "tool_use",
            "content": [
                { "type": "tool_use", "id": "a", "name": "first_try", "input": {} },
                { "type": "fallback" },
                { "type": "text", "text": "Looking." },
                { "type": "tool_use", "id": "b", "name": "open_record", "input": { "id": "x" } }
            ],
            "usage": { "input_tokens": 100, "cache_read_input_tokens": 20, "output_tokens": 7 }
        });
        let r = read(&message).unwrap();
        assert_eq!(r.content, "Looking.");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].name, "open_record");
        assert_eq!((r.prompt_tokens, r.output_tokens), (120, 7));
        let refused = read(&json!({ "stop_reason": "refusal", "content": [] })).unwrap_err();
        assert!(refused.downcast_ref::<AppError>().is_some_and(|e| e.code == "cloud_refused"));
    }

    #[test]
    fn a_kept_reply_goes_back_as_written_and_an_unanswered_call_as_not_run() {
        // Round 1's reply, with the thinking the API wants back.
        let reply = json!({ "stop_reason": "tool_use", "content": [
            { "type": "thinking", "thinking": "", "signature": "sig" },
            { "type": "tool_use", "id": "toolu_real", "name": "open_record", "input": { "id": "x" } }
        ] });
        let kept = kept(&reply).unwrap();
        assert!(super::kept(&json!({ "content": [{ "type": "text", "text": "Done." }] })).is_none());
        let messages = json!([
            { "role": "user", "content": "Earlier question" },
            { "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "lost_call", "arguments": {} } }] },
            { "role": "user", "content": "Open x" },
            { "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "open_record", "arguments": { "id": "x" } } }] },
            { "role": "tool", "content": "{\"name\":\"X\"}", "tool_name": "open_record" },
        ]);
        let b = body("claude-sonnet-5-5", &messages, None, "medium", 900, None, &[kept]);
        let turns = b["messages"].as_array().unwrap();
        assert_eq!(turns.len(), 5);
        // The earlier call that never got its result: answered as not run, before the next question.
        assert_eq!(turns[2]["content"][0]["type"], "tool_result");
        assert_eq!(turns[2]["content"][0]["is_error"], true);
        assert_eq!(turns[2]["content"][1]["text"], "Open x");
        // This session's reply, as Claude wrote it, and its result under its own id.
        assert_eq!(turns[3]["content"][0]["type"], "thinking");
        assert_eq!(turns[4]["content"][0]["tool_use_id"], "toolu_real");
        let _: anthropic::types::beta::messages::MessageCreateParams = serde_json::from_value(b).unwrap();
    }
}
