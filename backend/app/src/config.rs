use std::env;

use shared_kernel::{Actor, Channel};
use uuid::Uuid;

pub struct Config {
    pub database_url: String,
    pub addr: String,
    pub development: bool,
    pub dev_actor: Option<Actor>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let development = is_development(env::var("APP_ENV").ok().as_deref());
        let dev_actor = if development {
            Some(Actor::new(
                uuid_var("DEV_USER_ID")?,
                uuid_var("DEV_WORKSPACE_ID")?,
                vec!["audit:read".to_string(), "billing:read".to_string()],
                Channel::Web,
            ))
        } else {
            None
        };
        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL is required".to_string())?,
            addr: addr_from_env(),
            development,
            dev_actor,
        })
    }
}

fn is_development(app_env: Option<&str>) -> bool {
    app_env == Some("development")
}

pub fn addr_from_env() -> String {
    env::var("APP_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string())
}

fn uuid_var(name: &str) -> Result<Uuid, String> {
    env::var(name)
        .ok()
        .and_then(|value| Uuid::parse_str(&value).ok())
        .ok_or_else(|| format!("{name} must be a UUID when APP_ENV=development"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_development_value_turns_the_dev_actor_on() {
        assert!(is_development(Some("development")));
        for app_env in [
            Some("Development"),
            Some("DEV"),
            Some("prod"),
            Some(""),
            None,
        ] {
            assert!(!is_development(app_env), "{app_env:?}");
        }
    }
}
