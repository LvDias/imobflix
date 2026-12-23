use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Web,
    Mcp,
    Extension,
    Import,
    System,
    Assistant,
}

impl Channel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Channel::Web => "web",
            Channel::Mcp => "mcp",
            Channel::Extension => "extension",
            Channel::Import => "import",
            Channel::System => "system",
            Channel::Assistant => "assistant",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        match value {
            "web" => Ok(Channel::Web),
            "mcp" => Ok(Channel::Mcp),
            "extension" => Ok(Channel::Extension),
            "import" => Ok(Channel::Import),
            "system" => Ok(Channel::System),
            "assistant" => Ok(Channel::Assistant),
            other => Err(UseCaseError::Internal(format!("unknown channel {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_channel() {
        for channel in [
            Channel::Web,
            Channel::Mcp,
            Channel::Extension,
            Channel::Import,
            Channel::System,
            Channel::Assistant,
        ] {
            assert_eq!(Channel::parse(channel.as_str()).unwrap(), channel);
        }
        assert!(Channel::parse("fax").is_err());
    }
}
