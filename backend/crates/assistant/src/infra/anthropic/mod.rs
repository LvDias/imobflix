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

use crate::application::ports::{Model, ModelReply, OnText, Turn};
use events::Reading;

pub const MODEL: &str = "claude-opus-5-6";
const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
const VERSION: &str = "2026-10-21";
const MAX_TOKENS: u32 = 4_000;
const REPLY_MAX_BYTES: usize = 1_000_000;
const INSTRUCTIONS: &str = include_str!("instructions.txt");
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const SILENCE_TIMEOUT: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(180);

/// One request for each reply, never repeated here: each one may be charged.
#[derive(Debug)]
pub struct Anthropic {
    client: Client,
    endpoint: String,
    key: HeaderValue,
    tools: Vec<Value>,
}

impl Anthropic {
    pub fn new(key: &str, tools: Vec<Value>) -> Result<Self, String> {
        Self::with_silence(key, tools, SILENCE_TIMEOUT)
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
            tools,
        })
    }

    fn body(&self, turns: &[Turn], may_use_tools: bool) -> Value {
        json!({
            "model": MODEL,
            "max_tokens": MAX_TOKENS,
            "stream": true,
            "output_config": { "effort": "medium" },
            "cache_control": { "type": "ephemeral" },
            "system": [{
                "type": "text",
                "text": INSTRUCTIONS,
                "cache_control": { "type": "ephemeral" },
            }],
            "tools": self.tools,
            "tool_choice": { "type": if may_use_tools { "auto" } else { "none" } },
            "messages": messages(turns),
        })
    }

    async fn read(mut response: Response, on_text: &mut OnText<'_>) -> Result<ModelReply, String> {
        let mut reading = Reading::default();
        let mut received = 0;
        while let Some(bytes) = next_bytes(&mut response, &mut received).await? {
            reading.feed(&bytes, on_text)?;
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
        on_text: &mut OnText<'_>,
    ) -> Result<ModelReply, UseCaseError> {
        let response = self
            .client
            .post(&self.endpoint)
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", VERSION)
            .json(&self.body(turns, may_use_tools))
            .send()
            .await
            .map_err(|error| UseCaseError::ExternalService(without_text(&error)))?;
        let status = response.status().as_u16();
        let request_id = response.headers().get("request-id").cloned();
        let reply = if status == 200 {
            Self::read(response, on_text).await
        } else {
            let body = Self::read_error(response).await.unwrap_or_default();
            Err(format!("status {status}, {}", events::kind_of(&body)))
        };
        reply.map_err(|reason| {
            tracing::warn!(?request_id, "Anthropic did not complete a reply");
            UseCaseError::ExternalService(reason)
        })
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
            Turn::Reply(blocks) => ("assistant", blocks.clone()),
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
