use std::mem;

use serde_json::{Value, json};

use crate::application::ports::{ModelReply, OnText, ReplyEnd, ToolUse};

/// Puts a reply together from the events of the stream, whatever the size of each piece.
#[derive(Default)]
pub struct Reading {
    line: Vec<u8>,
    blocks: Vec<Value>,
    input: String,
    stop_reason: String,
    is_over: bool,
}

impl Reading {
    pub fn feed(&mut self, bytes: &[u8], on_text: &mut OnText<'_>) -> Result<(), String> {
        for byte in bytes {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = mem::take(&mut self.line);
            if let Some(data) = line.strip_prefix(b"data:") {
                let event = serde_json::from_slice(data)
                    .map_err(|_| "Anthropic: unreadable event".to_string())?;
                self.apply(&event, on_text)?;
            }
        }
        Ok(())
    }

    fn apply(&mut self, event: &Value, on_text: &mut OnText<'_>) -> Result<(), String> {
        match event["type"].as_str().unwrap_or_default() {
            "content_block_start" => {
                self.blocks.push(event["content_block"].clone());
                self.input.clear();
            }
            "content_block_delta" => self.append(&event["delta"], on_text),
            "content_block_stop" if !self.input.is_empty() => {
                if let Some(block) = self.blocks.last_mut() {
                    block["input"] = serde_json::from_str(&self.input).unwrap_or_default();
                }
            }
            "message_delta" => {
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    self.stop_reason = reason.into();
                }
            }
            "message_stop" => self.is_over = true,
            "error" => return Err(format!("stream, {}", kind_of(event))),
            _ => {}
        }
        Ok(())
    }

    fn append(&mut self, delta: &Value, on_text: &mut OnText<'_>) {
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
                on_text(more);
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

fn tool_use(block: &Value) -> Option<ToolUse> {
    Some(ToolUse {
        id: block["id"].as_str()?.into(),
        name: block["name"].as_str()?.into(),
        input: block["input"].as_object()?.clone().into(),
    })
}

/// The kind of an error, never its message, which may repeat what was sent.
pub fn kind_of(body: &Value) -> &'static str {
    match body["error"]["type"].as_str().unwrap_or_default() {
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
