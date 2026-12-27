mod events;
#[cfg(test)]
mod tests;

use std::time::Duration;

use async_trait::async_trait;
use axum::body::Bytes;
use reqwest::header::HeaderValue;
use reqwest::redirect::Policy;
use reqwest::{Client, Response};
use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use time::Date;

use crate::application::ports::{Model, ModelError, ModelReply, OnTold, Turn};
use crate::enterprise::entities::Usage;
use events::Reading;

pub const MODEL: &str = "claude-opus-5-6";
const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
const VERSION: &str = "2026-10-21";
const MAX_TOKENS: i64 = 4_000;
/// Millionths of a dollar for each token of `MODEL`, read on 2026-12-23 at
/// <https://platform.claude.com/docs/en/about-claude/pricing>. Change them together with it.
const INPUT: i64 = 4;
const CACHE_WRITE: i64 = 5;
const CACHE_READS_FOR_ONE: i64 = 5;
const OUTPUT: i64 = 20;
/// What the service adds to a request with tools, with room to spare.
const HIDDEN_TOKENS: i64 = 1_000;
const TEXT_BLOCKS: [&str; 5] = [
    "text",
    "tool_use",
    "tool_result",
    "thinking",
    "redacted_thinking",
];
const REPLY_MAX_BYTES: usize = 1_000_000;
const INSTRUCTIONS: &str = include_str!("instructions.txt");
const TEXT_INSTRUCTIONS: &str = include_str!("text_instructions.txt");
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const SILENCE_TIMEOUT: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(180);

/// One request for each reply, never repeated here: each one may be charged.
#[derive(Debug)]
pub struct Anthropic {
    client: Client,
    endpoint: String,
    key: HeaderValue,
    instructions: &'static str,
    effort: &'static str,
    tools: Vec<Value>,
}

impl Anthropic {
    pub fn new(key: &str, tools: Vec<Value>) -> Result<Self, String> {
        Self::with_silence(key, tools, SILENCE_TIMEOUT)
    }

    /// Improves one text, without any tool.
    pub fn for_texts(key: &str) -> Result<Self, String> {
        Ok(Self {
            instructions: TEXT_INSTRUCTIONS,
            effort: "low",
            ..Self::new(key, Vec::new())?
        })
    }

    fn with_silence(key: &str, tools: Vec<Value>, silence: Duration) -> Result<Self, String> {
        let mut key = HeaderValue::from_str(key)
            .map_err(|_| "the Anthropic key does not fit a header".to_string())?;
        key.set_sensitive(true);
        let client = Client::builder()
            .user_agent("backend/1.0")
            .redirect(Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(silence)
            .timeout(TIMEOUT)
            .build()
            .map_err(|_| "the HTTP client could not be built".to_string())?;
        Ok(Self {
            client,
            endpoint: ENDPOINT.into(),
            key,
            instructions: INSTRUCTIONS,
            effort: "medium",
            tools,
        })
    }

    fn body(&self, turns: &[Turn], may_use_tools: bool) -> Value {
        let mut body = json!({
            "model": MODEL,
            "max_tokens": MAX_TOKENS,
            "stream": true,
            "output_config": { "effort": self.effort },
            "cache_control": { "type": "ephemeral" },
            "system": [{
                "type": "text",
                "text": self.instructions,
                "cache_control": { "type": "ephemeral" },
            }],
            "messages": messages(turns),
        });
        // Without tools the API refuses a choice of tool.
        if !self.tools.is_empty() {
            body["tools"] = json!(self.tools);
            body["tool_choice"] = json!({ "type": if may_use_tools { "auto" } else { "none" } });
        }
        body
    }

    async fn read(mut response: Response, on_told: &mut OnTold<'_>) -> Result<ModelReply, String> {
        let mut reading = Reading::default();
        let mut received = 0;
        while let Some(bytes) = next_bytes(&mut response, &mut received).await? {
            reading.feed(&bytes, on_told)?;
        }
        reading.finish()
    }

    async fn read_error(mut response: Response) -> Result<Value, String> {
        let mut body = Vec::new();
        let mut received = 0;
        while let Some(bytes) = next_bytes(&mut response, &mut received).await? {
            body.extend_from_slice(&bytes);
        }
        Ok(serde_json::from_slice(&body).unwrap_or_default())
    }
}

async fn next_bytes(
    response: &mut Response,
    received: &mut usize,
) -> Result<Option<Bytes>, String> {
    let bytes = response.chunk().await;
    let bytes = bytes.map_err(|error| without_text(&error))?;
    *received += bytes.as_ref().map_or(0, Bytes::len);
    if *received > REPLY_MAX_BYTES {
        return Err("Anthropic: the reply is too big".into());
    }
    Ok(bytes)
}

#[async_trait]
impl Model for Anthropic {
    async fn reply(
        &self,
        turns: &[Turn],
        may_use_tools: bool,
        on_told: &mut OnTold<'_>,
    ) -> Result<ModelReply, ModelError> {
        let response = self
            .client
            .post(&self.endpoint)
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", VERSION)
            .json(&self.body(turns, may_use_tools))
            .send()
            .await
            .map_err(|error| ModelError {
                reason: without_text(&error),
                is_free: error.is_connect(),
            })?;
        let status = response.status().as_u16();
        let request_id = response.headers().get("request-id").cloned();
        let reply = if status == 200 {
            Self::read(response, on_told).await
        } else {
            let body = Self::read_error(response).await.unwrap_or_default();
            Err(format!("status {status}, {}", events::kind_of(&body)))
        };
        reply.map_err(|reason| {
            let is_free = (400..500).contains(&status) && status != 408;
            if is_free {
                tracing::error!(?request_id, %reason, "Anthropic refused a request");
            } else {
                tracing::warn!(?request_id, %reason, "Anthropic did not complete a reply");
            }
            ModelError { reason, is_free }
        })
    }

    /// A token takes at least one byte, so the bytes of the request never count less than its
    /// tokens. The reasoning sent back is the exception: it costs what it was said to have.
    fn most(&self, turns: &[Turn], may_use_tools: bool) -> Result<i64, UseCaseError> {
        let body = self.body(turns, may_use_tools);
        let messages = body["messages"].as_array().into_iter().flatten();
        let mut blocks = messages.flat_map(|message| message["content"].as_array());
        let is_text = |block: &Value| {
            let kind = block["type"].as_str();
            kind.is_some_and(|kind| TEXT_BLOCKS.contains(&kind))
        };
        if !blocks.all(|blocks| blocks.iter().all(is_text)) {
            let reason = "the cost of a block that is not text is unknown";
            return Err(UseCaseError::Internal(reason.into()));
        }
        let bytes = i64::try_from(body.to_string().len())
            .map_err(|_| UseCaseError::Internal("the request is too big".into()))?;
        let written = turns.iter().map(|turn| match turn {
            Turn::Reply { output_tokens, .. } => output_tokens.unwrap_or(MAX_TOKENS),
            _ => 0,
        });
        let input = bytes + HIDDEN_TOKENS + written.sum::<i64>();
        Ok(input * CACHE_WRITE + MAX_TOKENS * OUTPUT)
    }

    fn price(&self, usage: Usage) -> i64 {
        usage.input * INPUT
            + usage.cache_write * CACHE_WRITE
            + (usage.cache_read + CACHE_READS_FOR_ONE - 1) / CACHE_READS_FOR_ONE
            + usage.output.unwrap_or(MAX_TOKENS) * OUTPUT
    }

    fn name(&self) -> &'static str {
        MODEL
    }
}

/// What the library says may carry the address and more, so only the kind of failure goes on.
fn without_text(error: &reqwest::Error) -> String {
    let kind = if error.is_timeout() {
        "timeout"
    } else {
        "connection"
    };
    format!("Anthropic: {kind}")
}

/// Neighbours of the same role become one message.
fn messages(turns: &[Turn]) -> Vec<Value> {
    let mut messages: Vec<(&str, Vec<Value>)> = Vec::new();
    for turn in turns {
        let text = |text: String| vec![json!({ "type": "text", "text": text })];
        let (role, blocks) = match turn {
            Turn::Today(date) => ("user", text(today(*date))),
            Turn::Person(body) => ("user", text(body.clone())),
            Turn::Assistant(body) => ("assistant", text(body.clone())),
            Turn::Reply { blocks, .. } => ("assistant", blocks.clone()),
            Turn::Results(results) => {
                let result = |result: &crate::ToolResult| {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": result.tool_use_id,
                        "content": result.content,
                        "is_error": result.is_error,
                    })
                };
                ("user", results.iter().map(result).collect())
            }
        };
        match messages.last_mut() {
            Some((last, content)) if *last == role => content.extend(blocks),
            _ => messages.push((role, blocks)),
        }
    }
    messages
        .into_iter()
        .map(|(role, content)| json!({ "role": role, "content": content }))
        .collect()
}

fn today(date: Date) -> String {
    let weekday = [
        "segunda-feira",
        "terça-feira",
        "quarta-feira",
        "quinta-feira",
        "sexta-feira",
        "sábado",
        "domingo",
    ][usize::from(date.weekday().number_days_from_monday())];
    format!("Hoje é {weekday}, {date}.")
}
