use std::mem;

use serde_json::{Value, json};

use crate::application::ports::{ModelReply, OnTold, ReplyEnd, Told, ToolUse};
use crate::enterprise::entities::Usage;

/// Puts a reply together from the events of the stream, whatever the size of each piece.
#[derive(Default)]
pub struct Reading {
    line: Vec<u8>,
    blocks: Vec<Value>,
    input: String,
    stop_reason: String,
    usage: Option<Usage>,
    is_over: bool,
}

impl Reading {
    pub fn feed(&mut self, bytes: &[u8], on_told: &mut OnTold<'_>) -> Result<(), String> {
        for byte in bytes {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = mem::take(&mut self.line);
            if let Some(data) = line.strip_prefix(b"data:") {
                let event = serde_json::from_slice(data)
                    .map_err(|_| "Anthropic: unreadable event".to_string())?;
                self.apply(&event, on_told)?;
            }
        }
        Ok(())
    }

    fn apply(&mut self, event: &Value, on_told: &mut OnTold<'_>) -> Result<(), String> {
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                let told = &event["message"]["usage"];
                self.usage = tokens(&told["input_tokens"]).map(|input| Usage {
                    input,
                    cache_write: tokens(&told["cache_creation_input_tokens"]).unwrap_or(0),
                    cache_read: tokens(&told["cache_read_input_tokens"]).unwrap_or(0),
                    output: None,
                });
                if let Some(usage) = self.usage {
                    on_told(Told::Usage(usage));
                }
            }
            "content_block_start" => {
                self.blocks.push(event["content_block"].clone());
                self.input.clear();
            }
            "content_block_delta" => self.append(&event["delta"], on_told),
            "content_block_stop" if !self.input.is_empty() => {
                if let Some(block) = self.blocks.last_mut() {
                    block["input"] = serde_json::from_str(&self.input).unwrap_or_default();
                }
            }
            "message_delta" => {
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    self.stop_reason = reason.into();
                }
                // These counts are cumulative, and only the output always comes.
                let told = &event["usage"];
                if let Some(usage) = &mut self.usage {
                    let read = |name: &str, before| tokens(&told[name]).unwrap_or(before);
                    usage.input = read("input_tokens", usage.input);
                    usage.cache_write = read("cache_creation_input_tokens", usage.cache_write);
                    usage.cache_read = read("cache_read_input_tokens", usage.cache_read);
                    usage.output = tokens(&told["output_tokens"]).or(usage.output);
                }
            }
            // Before the end the output may still grow, so it is not told.
            "message_stop" => {
                self.is_over = true;
                if let Some(usage) = self.usage {
                    on_told(Told::Usage(usage));
                }
            }
            "error" => return Err(format!("stream, {}", kind_of(event))),
            _ => {}
        }
        Ok(())
    }

    fn append(&mut self, delta: &Value, on_told: &mut OnTold<'_>) {
        let field = match delta["type"].as_str() {
            Some("text_delta") => "text",
            Some("thinking_delta") => "thinking",
            Some("signature_delta") => "signature",
            Some("input_json_delta") => {
                self.input
                    .push_str(delta["partial_json"].as_str().unwrap_or_default());
                return;
            }
            _ => return,
        };
        let block = self.blocks.last_mut().and_then(Value::as_object_mut);
        if let (Some(block), Some(more)) = (block, delta[field].as_str())
            && let Value::String(text) = block.entry(field).or_insert_with(|| json!(""))
        {
            text.push_str(more);
            if field == "text" {
                on_told(Told::Text(more));
            }
        }
    }

    pub fn finish(mut self) -> Result<ModelReply, String> {
        if !self.is_over {
            return Err("Anthropic: the stream stopped halfway".into());
        }
        let end = match self.stop_reason.as_str() {
            "end_turn" => ReplyEnd::Complete,
            "tool_use" => ReplyEnd::Tools,
            "refusal" => ReplyEnd::Refused,
            _ => ReplyEnd::Cut,
        };
        // An empty text is refused when the reply goes back.
        self.blocks
            .retain(|block| block["type"] != "text" || block["text"] != "");
        let text = self.blocks.iter().filter(|block| block["type"] == "text");
        let text = text.filter_map(|block| block["text"].as_str()).collect();
        let tool_uses = if end == ReplyEnd::Tools {
            let uses = self.blocks.iter();
            uses.filter(|block| block["type"] == "tool_use")
                .map(tool_use)
                .collect::<Option<_>>()
                .ok_or("Anthropic: unreadable tool call")?
        } else {
            Vec::new()
        };
        Ok(ModelReply {
            blocks: self.blocks,
            text,
            tool_uses,
            end,
        })
    }
}

fn tokens(value: &Value) -> Option<i64> {
    let value = value.as_u64().and_then(|value| u32::try_from(value).ok());
    value.map(i64::from)
}

fn tool_use(block: &Value) -> Option<ToolUse> {
    Some(ToolUse {
        id: block["id"].as_str()?.into(),
        name: block["name"].as_str()?.into(),
        input: block["input"].as_object()?.clone().into(),
    })
}

/// The kind of an error, never its message, which may repeat what was sent.
pub fn kind_of(body: &Value) -> &'static str {
    let error = &body["error"];
    let message = error["message"].as_str().unwrap_or_default();
    // Only the beginning of the message tells the limit of the Console from a wrong request.
    if message.starts_with("You have reached your specified")
        || error["details"]["error_code"] == "enforced_spend_limit_reached"
    {
        return "spend limit reached at Anthropic";
    }
    match error["type"].as_str().unwrap_or_default() {
        "invalid_request_error" => "invalid_request_error",
        "authentication_error" => "authentication_error",
        "billing_error" => "billing_error",
        "permission_error" => "permission_error",
        "not_found_error" => "not_found_error",
        "request_too_large" => "request_too_large",
        "rate_limit_error" => "rate_limit_error",
        "api_error" => "api_error",
        "timeout_error" => "timeout_error",
        "overloaded_error" => "overloaded_error",
        _ => "unknown error",
    }
}
