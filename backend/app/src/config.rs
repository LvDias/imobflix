use std::env;

use auth::{AuthConfig, AuthKeys, AuthLimits};
use shared_kernel::{Actor, Channel};
use uuid::Uuid;

use crate::gateways::{Gateways, gateways};

const EXAMPLE_KEYS: [&str; 2] = [
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
];

pub struct Config {
    pub database_url: String,
    pub addr: String,
    pub development: bool,
    pub dev_actor: Option<Actor>,
    pub auth: AuthConfig,
    pub gateways: Gateways,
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
        let gateways = gateways(development, |name| {
            env::var(name).ok().filter(|value| !value.is_empty())
        })?;
        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL is required".to_string())?,
            addr: addr_from_env(),
            development,
            dev_actor,
            auth: AuthConfig {
                keys: auth_keys(
                    &env::var("AUTH_HMAC_KEY").unwrap_or_default(),
                    &env::var("AUTH_ENCRYPTION_KEY").unwrap_or_default(),
                    development,
                )?,
                limits: AuthLimits::default(),
                trusted_proxies: trusted_proxies(&env::var("TRUSTED_PROXIES").unwrap_or_default())?,
                evolution_webhook_key: gateways.evolution_webhook_key.clone(),
            },
            gateways,
        })
    }
}

fn is_development(app_env: Option<&str>) -> bool {
    app_env == Some("development")
}

pub fn addr_from_env() -> String {
    env::var("APP_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string())
}

fn auth_keys(hmac: &str, encryption: &str, development: bool) -> Result<AuthKeys, String> {
    let [hmac, encryption] = [hmac, encryption].map(str::to_ascii_lowercase);
    let is_example = |key: &String| EXAMPLE_KEYS.contains(&key.as_str());
    if !development && (is_example(&hmac) || is_example(&encryption)) {
        return Err("the keys of .env.example are only for APP_ENV=development".to_string());
    }
    if hmac == encryption {
        return Err("AUTH_HMAC_KEY and AUTH_ENCRYPTION_KEY must be different".to_string());
    }
    AuthKeys::from_hex(&hmac, &encryption).ok_or_else(|| {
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

    #[test]
    fn the_example_keys_are_refused_outside_development() {
        let own = "0f".repeat(32);
        let [hmac, encryption] = EXAMPLE_KEYS;
        let env_example = include_str!("../../../.env.example");
        assert!(env_example.contains(&format!("AUTH_HMAC_KEY={hmac}\n")));
        assert!(env_example.contains(&format!("AUTH_ENCRYPTION_KEY={encryption}\n")));

        assert!(auth_keys(hmac, encryption, true).is_ok());
        assert!(auth_keys(&own, &"f0".repeat(32), false).is_ok());
        for (hmac, encryption) in [
            (hmac, encryption),
            (encryption, hmac),
            (hmac, own.as_str()),
            (own.as_str(), encryption),
            (own.as_str(), &encryption.to_uppercase()),
        ] {
            assert!(auth_keys(hmac, encryption, false).is_err());
        }
    }

    #[test]
    fn missing_or_equal_keys_are_refused_everywhere() {
        let own = "0f".repeat(32);
        for development in [true, false] {
            assert!(auth_keys("", "", development).is_err());
            assert!(auth_keys(&own, "", development).is_err());
            assert!(auth_keys(&own, &own, development).is_err());
            assert!(auth_keys(&own, &own.to_uppercase(), development).is_err());
        }
    }
}
