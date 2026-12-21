use std::env;

use auth::{AuthConfig, AuthKeys, AuthLimits};
use shared_kernel::{Actor, Channel};
use uuid::Uuid;

pub struct Config {
    pub database_url: String,
    pub addr: String,
    pub development: bool,
    pub dev_actor: Option<Actor>,
    pub auth: AuthConfig,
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
            auth: AuthConfig {
                keys: auth_keys()?,
                limits: AuthLimits::default(),
                trusted_proxies: trusted_proxies(&env::var("TRUSTED_PROXIES").unwrap_or_default())?,
            },
        })
    }
}

fn is_development(app_env: Option<&str>) -> bool {
    app_env == Some("development")
}

pub fn addr_from_env() -> String {
    env::var("APP_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string())
}

fn auth_keys() -> Result<AuthKeys, String> {
    AuthKeys::from_hex(
        &env::var("AUTH_HMAC_KEY").unwrap_or_default(),
        &env::var("AUTH_ENCRYPTION_KEY").unwrap_or_default(),
    )
    .ok_or_else(|| {
        "AUTH_HMAC_KEY and AUTH_ENCRYPTION_KEY must be 64 hexadecimal digits each".to_string()
    })
}

fn trusted_proxies(value: &str) -> Result<Vec<auth::IpNet>, String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|network| !network.is_empty())
        .map(|network| {
            network
                .parse()
                .map_err(|_| "TRUSTED_PROXIES must be networks like 172.18.0.0/16".to_string())
        })
        .collect()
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

    #[test]
    fn trusted_proxies_is_a_list_of_networks_and_empty_by_default() {
        assert_eq!(trusted_proxies("").unwrap(), vec![]);
        assert_eq!(trusted_proxies("172.16.0.0/12, fd00::/8").unwrap().len(), 2);
        assert!(trusted_proxies("172.16.0.0/12, caddy").is_err());
    }
}
