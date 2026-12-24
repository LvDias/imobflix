use assistant::{AssistantConfig, Workspaces};
use uuid::Uuid;

const MODEL_OF_THE_TEXT: &str = "claude-opus-5-6";

pub fn assistant_config(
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
    for (name, wrong) in [
        (
            "ASSISTANT_MONTHLY_BUDGET_USD",
            "ASSISTANT_MONTHLY_BUDGET_USD must be whole dollars above zero",
        ),
        (
            "ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD",
            "ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD must be whole dollars above zero",
        ),
    ] {
        let budget = value(name).and_then(|value| value.parse::<u32>().ok());
        if !budget.is_some_and(|dollars| dollars > 0) {
            return Err(wrong);
        }
    }
    if value("ASSISTANT_MODEL").as_deref() != Some(MODEL_OF_THE_TEXT) {
        return Err("ASSISTANT_MODEL must be the model the accepted text speaks of");
    }
    let workspaces = value("ASSISTANT_WORKSPACES").and_then(|value| workspaces(&value));
    workspaces
        .map(|workspaces| Some(AssistantConfig { workspaces }))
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
    use super::*;

    const ID: &str = "019b0000-0000-7000-8000-000000000001";
    const COMPLETE: [(&str, &str); 5] = [
        ("ANTHROPIC_API_KEY", "invented"),
        ("ASSISTANT_MONTHLY_BUDGET_USD", "50"),
        ("ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD", "5"),
        ("ASSISTANT_MODEL", MODEL_OF_THE_TEXT),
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
            assert_eq!(config, Some(AssistantConfig { workspaces }), "{value}");
        }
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
