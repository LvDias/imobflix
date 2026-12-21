use std::env;

use auth::{AccessTokenKeys, AuthConfig, AuthKeys, AuthLimits, Email, PhoneCodeBudget};
use axum::http::Uri;
use shared_kernel::{Actor, Channel, S3Config};
use uuid::Uuid;

use crate::gateways::{Gateways, gateways};
use crate::storage::StorageConfig;

const EXAMPLE_KEYS: [&str; 3] = [
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
    "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
];

pub struct Config {
    pub database_url: String,
    pub addr: String,
    pub development: bool,
    pub dev_actor: Option<Actor>,
    pub auth: AuthConfig,
    pub gateways: Gateways,
    pub storage: StorageConfig,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let key = |name| env::var(name).unwrap_or_default().to_ascii_lowercase();
        let [hmac, encryption, signing, previous] = [
            "AUTH_HMAC_KEY",
            "AUTH_ENCRYPTION_KEY",
            "AUTH_JWT_KEY",
            "AUTH_JWT_PREVIOUS_KEY",
        ]
        .map(key);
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
                keys: auth_keys(&hmac, &encryption, development)?,
                access_token_keys: access_token_keys(
                    &signing,
                    &previous,
                    [&hmac, &encryption],
                    development,
                )?,
                limits: AuthLimits::default(),
                trusted_proxies: trusted_proxies(&env::var("TRUSTED_PROXIES").unwrap_or_default())?,
                evolution_webhook_key: gateways.evolution_webhook_key.clone(),
                phone_code_budget: phone_code_budget(
                    env::var("PHONE_CODE_DAILY_CEILING_CENTS").ok().as_deref(),
                    env::var("PHONE_CODE_PRICE_MILLS").ok().as_deref(),
                    &env::var("ALERT_EMAIL").unwrap_or_default(),
                    development,
                )?,
                web_url: web_url(&env::var("WEB_URL").unwrap_or_default(), development)?,
            },
            gateways,
            storage: storage()?,
        })
    }
}

fn storage() -> Result<StorageConfig, String> {
    let endpoint = required("S3_ENDPOINT")?;
    Ok(StorageConfig {
        public_endpoint: required("S3_PUBLIC_ENDPOINT").unwrap_or_else(|_| endpoint.clone()),
        internal: S3Config {
            endpoint,
            region: required("S3_REGION")?,
            bucket: required("S3_BUCKET")?,
            access_key: required("S3_ACCESS_KEY")?,
            secret_key: required("S3_SECRET_KEY")?,
        },
    })
}

fn required(name: &str) -> Result<String, String> {
    env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{name} is required"))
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

fn access_token_keys(
    signing: &str,
    previous: &str,
    others: [&str; 2],
    development: bool,
) -> Result<AccessTokenKeys, String> {
    if !development
        && [signing, previous]
            .iter()
            .any(|key| EXAMPLE_KEYS.contains(key))
    {
        return Err("the keys of .env.example are only for APP_ENV=development".to_string());
    }
    if signing.is_empty() {
        return Err("AUTH_JWT_KEY is required".to_string());
    }
    if signing == previous || others.contains(&signing) || others.contains(&previous) {
        return Err("AUTH_JWT_KEY must be different from every other AUTH_* key".to_string());
    }
    let previous = Some(previous).filter(|key| !key.is_empty());
    AccessTokenKeys::from_hex(signing, previous).ok_or_else(|| {
        "AUTH_JWT_KEY, and AUTH_JWT_PREVIOUS_KEY when set, must be 64 hexadecimal digits"
            .to_string()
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

fn phone_code_budget(
    daily_ceiling_cents: Option<&str>,
    unit_price_mills: Option<&str>,
    alert_email: &str,
    development: bool,
) -> Result<PhoneCodeBudget, String> {
    let alert_email = match alert_email.trim() {
        "" if development => None,
        address => Some(
            Email::parse(address)
                .map_err(|_| "ALERT_EMAIL must be a valid e-mail address".to_string())?,
        ),
    };
    let default = PhoneCodeBudget::default();
    Ok(PhoneCodeBudget {
        daily_ceiling_cents: daily_ceiling_cents.map_or(
            Ok(default.daily_ceiling_cents),
            |value| {
                value.parse().map_err(|_| {
                    "PHONE_CODE_DAILY_CEILING_CENTS must be an amount in cents".to_string()
                })
            },
        )?,
        unit_price_mills: unit_price_mills.map_or(Ok(default.unit_price_mills), |value| {
            value.parse().map_err(|_| {
                "PHONE_CODE_PRICE_MILLS must be above zero, in thousandths of a real".to_string()
            })
        })?,
        alert_email,
    })
}

fn web_url(value: &str, development: bool) -> Result<String, String> {
    let is_origin = value.parse::<Uri>().is_ok_and(|uri| {
        let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
            return false;
        };
        let is_scheme_allowed = scheme == "https" || (development && scheme == "http");
        is_scheme_allowed
            && !authority.host().is_empty()
            && !authority.as_str().contains('@')
            && value == format!("{scheme}://{authority}")
    });
    if !is_origin {
        return Err("WEB_URL must be the public address of the site, like https://example.com, without a final slash; http only when APP_ENV=development".to_string());
    }
    Ok(value.to_string())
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
    fn the_phone_code_budget_has_defaults_and_refuses_a_free_or_malformed_price() {
        let default = phone_code_budget(None, None, " ", true).unwrap();
        assert_eq!(default.daily_ceiling_cents, 2_000);
        assert_eq!(default.unit_price_mills.get(), 35);
        assert_eq!(default.alert_email, None);
        let custom = phone_code_budget(Some("500"), Some("50"), "a@example.com", false);
        assert_eq!(custom.unwrap().daily_ceiling_cents, 500);
        for (ceiling, price) in [("20,00", "35"), ("-1", "35"), ("2000", "0"), ("2000", "")] {
            assert!(phone_code_budget(Some(ceiling), Some(price), "", true).is_err());
        }
    }

    #[test]
    fn the_alert_address_is_required_outside_development_and_always_valid() {
        assert!(phone_code_budget(None, None, "", false).is_err());
        assert!(phone_code_budget(None, None, "a@example.com", false).is_ok());
        for development in [true, false] {
            assert!(phone_code_budget(None, None, "alertas", development).is_err());
        }
    }

    #[test]
    fn web_url_is_an_origin_and_https_outside_development() {
        for value in ["https://example.com", "https://example.com:8443"] {
            assert_eq!(web_url(value, false).unwrap(), value);
        }
        assert!(web_url("http://localhost:3000", true).is_ok());
        assert!(web_url("http://localhost:3000", false).is_err());
        for value in [
            "",
            "example.com",
            "/convite",
            "https://",
            "https://example.com/",
            "https://example.com/app",
            "https://example.com?a=b",
            "https://user@example.com",
            "ftp://example.com",
        ] {
            assert!(web_url(value, true).is_err(), "{value}");
        }
    }

    #[test]
    fn the_example_keys_are_refused_outside_development() {
        let own = "0f".repeat(32);
        let [hmac, encryption, _] = EXAMPLE_KEYS;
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
    fn the_signing_key_is_required_and_never_shared_or_an_example() {
        let [own, old] = ["0f".repeat(32), "f0".repeat(32)];
        let [hmac, encryption, example] = EXAMPLE_KEYS;
        let others = [hmac, encryption];
        let env_example = include_str!("../../../.env.example");
        assert!(env_example.contains(&format!("AUTH_JWT_KEY={example}\n")));

        assert!(access_token_keys(example, "", others, true).is_ok());
        for development in [true, false] {
            assert!(access_token_keys(&own, "", others, development).is_ok());
            assert!(access_token_keys(&own, &old, others, development).is_ok());
            for (signing, previous) in [
                ("", ""),
                ("0f", ""),
                (own.as_str(), "0f"),
                (own.as_str(), own.as_str()),
                (hmac, ""),
                (own.as_str(), encryption),
            ] {
                assert!(access_token_keys(signing, previous, others, development).is_err());
            }
        }
        assert!(access_token_keys(example, "", others, false).is_err());
        assert!(access_token_keys(&own, example, others, false).is_err());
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
