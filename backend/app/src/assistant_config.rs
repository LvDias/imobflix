use std::sync::Arc;

use assistant::{Anthropic, AssistantConfig, Ceilings, MODEL, Workspaces};
use auth::Email;
use uuid::Uuid;

use crate::assistant_chat::{Chat, definitions};
use crate::shutdown::Stopping;

const MICROS: i64 = 1_000_000;

/// What is wrong never says the value of a variable, least of all of the key.
pub fn chat(
    read: impl Fn(&str) -> Option<String>,
    stopping: Stopping,
) -> Result<Option<Chat>, String> {
    let Some(config) = assistant_config(&read)? else {
        return Ok(None);
    };
    let key = read("ANTHROPIC_API_KEY").unwrap_or_default();
    let model = Anthropic::new(key.trim(), definitions())?;
    let improver = Anthropic::for_texts(key.trim())?;
    let alert_email = match read("ASSISTANT_ALERT_EMAIL").unwrap_or_default().trim() {
        "" => None,
        address => Some(
            Email::parse(address)
                .map_err(|_| "ASSISTANT_ALERT_EMAIL must be a valid e-mail address")?,
        ),
    };
    Ok(Some(Chat {
        config,
        model: Arc::new(model),
        improver: Arc::new(improver),
        alert_email,
        stopping,
    }))
}

fn assistant_config(
    read: impl Fn(&str) -> Option<String>,
) -> Result<Option<AssistantConfig>, &'static str> {
    let value = |name| {
        read(name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    if value("ANTHROPIC_API_KEY").is_none() {
        return Ok(None);
    }
    let budget = |name| {
        let dollars = value(name).and_then(|value| value.parse::<u32>().ok());
        let dollars = dollars.filter(|dollars| *dollars > 0);
        dollars.map(|dollars| i64::from(dollars) * MICROS)
    };
    let ceilings = Ceilings {
        everyone: budget("ASSISTANT_MONTHLY_BUDGET_USD")
            .ok_or("ASSISTANT_MONTHLY_BUDGET_USD must be whole dollars above zero")?,
        account: budget("ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD")
            .ok_or("ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD must be whole dollars above zero")?,
    };
    if value("ASSISTANT_MODEL").as_deref() != Some(MODEL) {
        return Err("ASSISTANT_MODEL must be the model the accepted text speaks of");
    }
    let workspaces = value("ASSISTANT_WORKSPACES").and_then(|value| workspaces(&value));
    workspaces
        .map(|workspaces| {
            Some(AssistantConfig {
                workspaces,
                ceilings,
            })
        })
        .ok_or("ASSISTANT_WORKSPACES must be * or a list of account ids")
}

fn workspaces(value: &str) -> Option<Workspaces> {
    if value == "*" {
        return Some(Workspaces::All);
    }
    let ids = value.split(',').map(|id| Uuid::parse_str(id.trim()));
    ids.collect::<Result<_, _>>().ok().map(Workspaces::Only)
}

#[cfg(test)]
mod tests {
    use tokio::sync::watch;

    use super::*;

    const ID: &str = "019b0000-0000-7000-8000-000000000001";
    const COMPLETE: [(&str, &str); 5] = [
        ("ANTHROPIC_API_KEY", "invented"),
        ("ASSISTANT_MONTHLY_BUDGET_USD", "50"),
        ("ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD", "5"),
        ("ASSISTANT_MODEL", MODEL),
        ("ASSISTANT_WORKSPACES", ID),
    ];

    fn with(name: &str, value: Option<&str>) -> Result<Option<AssistantConfig>, &'static str> {
        assistant_config(|asked| {
            if asked == name {
                return value.map(str::to_string);
            }
            let found = COMPLETE.iter().find(|(name, _)| *name == asked);
            found.map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn only_a_complete_configuration_turns_the_chat_on() {
        let id = Uuid::parse_str(ID).unwrap();
        for (value, workspaces) in [
            ("*", Workspaces::All),
            (ID, Workspaces::Only(vec![id])),
            (&format!("{ID}, {ID}"), Workspaces::Only(vec![id, id])),
        ] {
            let config = with("ASSISTANT_WORKSPACES", Some(value)).unwrap();
            let ceilings = Ceilings {
                everyone: 50_000_000,
                account: 5_000_000,
            };
            let expected = AssistantConfig {
                workspaces,
                ceilings,
            };
            assert_eq!(config, Some(expected), "{value}");
        }
    }

    #[test]
    fn production_asks_only_for_the_key_and_the_accounts() {
        let compose = include_str!("../../../deploy/compose.prod.yml");
        let default = |name: &str| {
            let (_, rest) = compose.split_once(&format!("{name}: ${{{name}:-")).unwrap();
            rest.split_once('}').unwrap().0.to_string()
        };
        let typed = |values: &[(&str, &str)]| {
            assistant_config(|asked| {
                let found = values.iter().find(|(name, _)| *name == asked);
                Some(found.map_or_else(|| default(asked), |(_, value)| value.to_string()))
            })
        };
        assert_eq!(typed(&[]), Ok(None));
        let key = ("ANTHROPIC_API_KEY", "invented");
        let wrong = typed(&[key]).unwrap_err();
        assert!(wrong.starts_with("ASSISTANT_WORKSPACES"), "{wrong}");
        let expected = AssistantConfig {
            workspaces: Workspaces::Only(vec![Uuid::parse_str(ID).unwrap()]),
            ceilings: Ceilings {
                everyone: 10_000_000,
                account: 5_000_000,
            },
        };
        let config = typed(&[key, ("ASSISTANT_WORKSPACES", ID)]);
        assert_eq!(config, Ok(Some(expected)));
    }

    #[test]
    fn a_key_that_does_not_fit_a_header_is_refused_without_showing_it() {
        let with_key = |key: &str| {
            chat(
                |asked| {
                    let found = COMPLETE.iter().find(|(name, _)| *name == asked);
                    found.map(|(name, value)| match *name {
                        "ANTHROPIC_API_KEY" => key.to_string(),
                        _ => value.to_string(),
                    })
                },
                watch::channel(false).1,
            )
        };
        assert!(with_key(" invented ").unwrap().is_some());
        assert!(with_key("").unwrap().is_none());
        let wrong = with_key("inven\nted").err().unwrap();
        assert!(!wrong.contains("inven"), "{wrong}");
    }

    #[test]
    fn the_address_of_the_alert_may_be_missing_but_not_wrong() {
        let with_address = |address: Option<&str>| {
            chat(
                |asked| {
                    if asked == "ASSISTANT_ALERT_EMAIL" {
                        return address.map(str::to_string);
                    }
                    let found = COMPLETE.iter().find(|(name, _)| *name == asked);
                    found.map(|(_, value)| value.to_string())
                },
                watch::channel(false).1,
            )
        };
        for (value, expected) in [
            (None, None),
            (Some(" "), None),
            (Some(" alertas@example.com "), Some("alertas@example.com")),
        ] {
            let chat = with_address(value).unwrap().unwrap();
            let address = chat.alert_email.as_ref().map(Email::address);
            assert_eq!(address, expected);
        }
        let wrong = with_address(Some("alertas")).err().unwrap();
        assert!(wrong.starts_with("ASSISTANT_ALERT_EMAIL"));
    }

    #[test]
    fn without_the_key_it_is_off_and_nothing_is_wrong() {
        for value in [None, Some(""), Some("  ")] {
            assert_eq!(with("ANTHROPIC_API_KEY", value), Ok(None));
        }
    }

    #[test]
    fn a_wrong_variable_is_named_without_its_value() {
        for (name, values) in [
            ("ASSISTANT_MONTHLY_BUDGET_USD", ["0", "-1", "5,5"]),
            ("ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD", ["0", "abc", "1.5"]),
            ("ASSISTANT_MODEL", ["claude", "*", "claude-sonnet-5-6"]),
            ("ASSISTANT_WORKSPACES", [",", "**", "019b"]),
        ] {
            for value in values.map(Some).into_iter().chain([None, Some("")]) {
                let wrong = with(name, value).unwrap_err();
                assert!(wrong.starts_with(name), "{name} {value:?}");
            }
        }
    }
}
