use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::net::{IpAddr, Ipv4Addr};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;

use auth::{
    AccessTokenKeys, AuthConfig, AuthKeys, AuthLimits, CreciReviewAccounts, Email, PhoneCodeBudget,
    TermsSchedule,
};
use axum::http::Uri;
use catalogue::{CatalogueSwitches, Creci, ReadingLimits};
use customers::DepartureSwitches;
use shared_kernel::S3Config;
use sites::{SiteAccounts, SiteSwitches};
use time::Duration;
use uuid::Uuid;

use crate::gateways::{Gateways, gateways};
use crate::photo_space::ServerDisk;
use crate::storage::StorageConfig;
use crate::uploads::UploadLimits;
use properties::PhotoSpace;

const EXAMPLE_KEYS: [&str; 3] = [
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
    "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
];

pub struct Config {
    pub database_url: String,
    pub addr: String,
    pub development: bool,
    pub auth: AuthConfig,
    pub gateways: Gateways,
    pub storage: StorageConfig,
    pub upload_limits: UploadLimits,
    pub photo_space: PhotoSpace,
    pub departures: DepartureSwitches,
    pub sites: SiteSwitches,
    pub catalogue: CatalogueSwitches,
    pub referrals_enabled: bool,
    pub owner_notice_retention: Option<Duration>,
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
        let switch = |name| is_on(name, env::var(name).ok().as_deref());
        let development = is_development(env::var("APP_ENV").ok().as_deref());
        let gateways = gateways(development, |name| {
            env::var(name).ok().filter(|value| !value.is_empty())
        })?;
        let departures = departure_switches(
            development,
            env::var("DEPARTURE_PACKAGES_ENABLED").ok().as_deref(),
            env::var("DEPARTURE_WAIT_TERM_ENABLED").ok().as_deref(),
            env::var("DEPARTURE_ORIGINALS_TERM_ENABLED").ok().as_deref(),
        )?;
        let agency_creation_enabled = switch("AGENCY_CREATION_ENABLED")?;
        let departures_enabled = departures_enabled(
            development,
            agency_creation_enabled,
            env::var("DEPARTURES_ENABLED").ok().as_deref(),
        )?;
        let sites = site_switches(development, |name| env::var(name).ok())?;
        let catalogue = catalogue_switches(development, |name| env::var(name).ok())?;
        let web_url = web_url(&env::var("WEB_URL").unwrap_or_default(), development)?;
        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL is required".to_string())?,
            addr: addr_from_env(),
            development,
            auth: AuthConfig {
                keys: auth_keys(&hmac, &encryption, development)?,
                access_token_keys: access_token_keys(
                    &signing,
                    &previous,
                    [&hmac, &encryption],
                    development,
                )?,
                limits: AuthLimits::default(),
                terms: TermsSchedule::parse(&env::var("TERMS_VERSIONS").unwrap_or_default())
                    .map_err(|error| format!("TERMS_VERSIONS {error}"))?,
                trusted_proxies: trusted_proxies(
                    &env::var("TRUSTED_PROXIES").unwrap_or_default(),
                    development,
                )?,
                evolution_webhook_key: gateways.evolution_webhook_key.clone(),
                phone_code_budget: phone_code_budget(
                    env::var("PHONE_CODE_DAILY_CEILING_CENTS").ok().as_deref(),
                    env::var("PHONE_CODE_PRICE_MILLS").ok().as_deref(),
                    &env::var("ALERT_EMAIL").unwrap_or_default(),
                    development,
                )?,
                support_email: required_email(
                    "NEXT_PUBLIC_SUPPORT_EMAIL",
                    &env::var("NEXT_PUBLIC_SUPPORT_EMAIL").unwrap_or_default(),
                    development,
                )?,
                web_url: web_url.clone(),
                agency_creation_enabled,
                departures_enabled,
                sign_up_open: sign_up_open(env::var("SIGN_UP_OPEN").ok().as_deref())?,
                own_account_inviters: own_account_inviters(
                    &env::var("OWN_ACCOUNT_INVITERS").unwrap_or_default(),
                )?,
                properties_enabled: switch("PROPERTIES_ENABLED")?,
                developments_enabled: switch("DEVELOPMENTS_ENABLED")?,
                development_units_enabled: switch("DEVELOPMENT_UNITS_ENABLED")?,
                rental_months_enabled: switch("RENTAL_MONTHS_ENABLED")?,
                ad_texts_enabled: switch("AD_TEXTS_ENABLED")?,
                rental_fees_enabled: switch("RENTAL_FEES_ENABLED")?,
                transfer_shares_enabled: switch("TRANSFER_SHARES_ENABLED")?,
                agency_properties_enabled: agency_properties_enabled(
                    development,
                    env::var("AGENCY_PROPERTIES_ENABLED").ok().as_deref(),
                )?,
                contract_templates_enabled: switch("CONTRACT_TEMPLATES_ENABLED")?,
                contract_extra_fields_enabled: switch("CONTRACT_EXTRA_FIELDS_ENABLED")?,
                visits_enabled: switch("VISITS_ENABLED")?,
                property_visits_enabled: switch("PROPERTY_VISITS_ENABLED")?,
                owner_search_enabled: switch("OWNER_SEARCH_ENABLED")?,
                account_balances_enabled: switch("ACCOUNT_BALANCES_ENABLED")?,
                undo_import_enabled: switch("UNDO_IMPORT_ENABLED")?,
                auto_charges_enabled: switch("AUTO_CHARGES_ENABLED")?,
                property_match_enabled: switch("PROPERTY_MATCH_ENABLED")?,
                proposals_enabled: switch("PROPOSALS_ENABLED")?,
                rent_funnel_enabled: switch("RENT_FUNNEL_ENABLED")?,
                proposals_on_home_enabled: switch("PROPOSALS_ON_HOME_ENABLED")?,
                authorization_fee_hint_enabled: switch("AUTHORIZATION_FEE_HINT_ENABLED")?,
                morning_email_enabled: switch("MORNING_EMAIL_ENABLED")?,
                person_event_retention: retention(
                    "PERSON_EVENT_RETENTION_DAYS",
                    &env::var("PERSON_EVENT_RETENTION_DAYS").unwrap_or_default(),
                )?,
                creci_review: creci_review(
                    development,
                    env::var("CRECI_REVIEW_ENABLED").ok().as_deref(),
                    &env::var("CRECI_REVIEW_WORKSPACES").unwrap_or_default(),
                )?,
            },
            gateways,
            storage: storage(&web_url, development)?,
            upload_limits: upload_limits(|name| env::var(name).ok())?,
            photo_space: photo_space(|name| env::var(name).ok())?,
            departures,
            sites,
            catalogue,
            referrals_enabled: switch("REFERRALS_ENABLED")?,
            owner_notice_retention: retention(
                "OWNER_NOTICE_RETENTION_DAYS",
                &env::var("OWNER_NOTICE_RETENTION_DAYS").unwrap_or_default(),
            )?,
        })
    }
}

fn storage(web_url: &str, development: bool) -> Result<StorageConfig, String> {
    let endpoint = required("S3_ENDPOINT")?;
    Ok(StorageConfig {
        public_endpoint: public_endpoint(
            &env::var("S3_PUBLIC_ENDPOINT").unwrap_or_default(),
            &endpoint,
            web_url,
            development,
        )?,
        internal: S3Config {
            endpoint,
            region: required("S3_REGION")?,
            bucket: required("S3_BUCKET")?,
            access_key: required("S3_ACCESS_KEY")?,
            secret_key: required("S3_SECRET_KEY")?,
        },
    })
}

fn public_endpoint(
    value: &str,
    internal: &str,
    web_url: &str,
    development: bool,
) -> Result<String, String> {
    if development {
        return Ok(if value.is_empty() { internal } else { value }.to_string());
    }
    let host = |url: &str| {
        let uri = url.parse::<Uri>().ok()?;
        Some(uri.host()?.to_ascii_lowercase())
    };
    if !is_origin(value, false) || host(value) == host(web_url) {
        return Err("S3_PUBLIC_ENDPOINT must be the public https address of the bucket, on another host than WEB_URL, without a final slash".to_string());
    }
    Ok(value.to_string())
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

fn trusted_proxies(value: &str, development: bool) -> Result<Vec<auth::IpNet>, String> {
    let networks = value
        .split(',')
        .map(str::trim)
        .filter(|network| !network.is_empty())
        .map(|network| {
            network
                .parse()
                .map_err(|_| "TRUSTED_PROXIES must be networks like 172.18.0.0/16".to_string())
        })
        .collect::<Result<Vec<auth::IpNet>, String>>()?;
    let is_wide = |network: &auth::IpNet| {
        network.prefix_len()
            < match network.addr() {
                IpAddr::V4(_) => 24,
                IpAddr::V6(address) if address.to_ipv4_mapped().is_some() => 120,
                IpAddr::V6(_) => 64,
            }
            || network.contains(&IpAddr::V6(Ipv4Addr::UNSPECIFIED.to_ipv6_mapped()))
                && network.prefix_len() < 120
    };
    if !development && (networks.is_empty() || networks.iter().any(is_wide)) {
        return Err("TRUSTED_PROXIES must list only the production proxy, in networks of /24 (IPv4) or /64 (IPv6) at most".to_string());
    }
    Ok(networks)
}

fn required_email(name: &str, value: &str, development: bool) -> Result<Option<Email>, String> {
    match value.trim() {
        "" if development => Ok(None),
        address => Email::parse(address)
            .map(Some)
            .map_err(|_| format!("{name} must be a valid e-mail address")),
    }
}

fn phone_code_budget(
    daily_ceiling_cents: Option<&str>,
    unit_price_mills: Option<&str>,
    alert_email: &str,
    development: bool,
) -> Result<PhoneCodeBudget, String> {
    let alert_email = required_email("ALERT_EMAIL", alert_email, development)?;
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

fn is_on(name: &str, value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("" | "false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(format!("{name} must be true or false")),
    }
}

/// Refused in production until a departure, a merge and an erasure know the properties of an agency.
fn agency_properties_enabled(development: bool, value: Option<&str>) -> Result<bool, String> {
    let enabled = is_on("AGENCY_PROPERTIES_ENABLED", value)?;
    if enabled && !development {
        return Err(
            "AGENCY_PROPERTIES_ENABLED: this version only accepts it when APP_ENV=development"
                .to_string(),
        );
    }
    Ok(enabled)
}

/// Without it, an agency would have people that nobody can remove.
fn departures_enabled(
    development: bool,
    agency_creation: bool,
    value: Option<&str>,
) -> Result<bool, String> {
    let enabled = is_on("DEPARTURES_ENABLED", value)?;
    if agency_creation && !enabled && !development {
        return Err("AGENCY_CREATION_ENABLED needs DEPARTURES_ENABLED".to_string());
    }
    Ok(enabled)
}

/// The two terms erase for good. The documents that wait never go before the original: the CPF would leave
/// the package and stay hidden in the agency.
fn departure_switches(
    development: bool,
    packages: Option<&str>,
    waits: Option<&str>,
    originals: Option<&str>,
) -> Result<DepartureSwitches, String> {
    let switches = DepartureSwitches {
        packages: is_on("DEPARTURE_PACKAGES_ENABLED", packages)?,
        originals: is_on("DEPARTURE_ORIGINALS_TERM_ENABLED", originals)?,
        waits: is_on("DEPARTURE_WAIT_TERM_ENABLED", waits)?,
    };
    if switches.waits && !switches.originals {
        return Err(
            "DEPARTURE_WAIT_TERM_ENABLED needs DEPARTURE_ORIGINALS_TERM_ENABLED".to_string(),
        );
    }
    if switches.originals && !switches.packages {
        return Err(
            "DEPARTURE_ORIGINALS_TERM_ENABLED needs DEPARTURE_PACKAGES_ENABLED".to_string(),
        );
    }
    // What a closed deal requires (criterion 74) is not a final list yet.
    if switches.originals && !development {
        return Err("DEPARTURE_ORIGINALS_TERM_ENABLED: this version only accepts it when APP_ENV=development".to_string());
    }
    Ok(switches)
}

/// The list is read also with the switch off, so that a wrong one never waits for the day it is turned on.
fn site_switches(
    development: bool,
    read: impl Fn(&str) -> Option<String>,
) -> Result<SiteSwitches, String> {
    let switch = |name| is_on(name, read(name).as_deref());
    let accounts = site_accounts(
        &read("BROKER_SITES_WORKSPACES").unwrap_or_default(),
        switch("CRECI_REVIEW_ENABLED")?,
    )?;
    let is_indexed = switch("BROKER_SITES_INDEXED")?;
    let is_enabled = switch("BROKER_SITES_ENABLED")?;
    // The screens and the address of the visitor behind the server of the pages come in another version.
    if is_enabled && !development {
        return Err(
            "BROKER_SITES_ENABLED: this version only accepts it when APP_ENV=development"
                .to_string(),
        );
    }
    Ok(SiteSwitches {
        is_enabled,
        accounts,
        is_indexed,
    })
}

/// The list and the numbers are read also with the switch off, as the ones of the sites.
fn catalogue_switches(
    development: bool,
    read: impl Fn(&str) -> Option<String>,
) -> Result<CatalogueSwitches, String> {
    let accounts = catalogue_accounts(&read("CATALOGUE_WORKSPACES").unwrap_or_default())?;
    let limits = reading_limits(&read)?;
    let is_enabled = is_on("CATALOGUE_ENABLED", read("CATALOGUE_ENABLED").as_deref())?;
    // Its other parts, the scripts of a restore and the texts read by a lawyer come in other versions.
    if is_enabled && !development {
        return Err(
            "CATALOGUE_ENABLED: this version only accepts it when APP_ENV=development".to_string(),
        );
    }
    Ok(CatalogueSwitches {
        is_enabled,
        accounts,
        limits,
    })
}

/// Each account with the CRECI that was looked at, because the one of the profile is typed by the person.
fn catalogue_accounts(value: &str) -> Result<BTreeMap<Uuid, Creci>, String> {
    if value.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut accounts = BTreeMap::new();
    for item in value.split(',') {
        let item = item.trim().split_once(':');
        let account =
            item.and_then(|(id, creci)| Some((Uuid::parse_str(id).ok()?, Creci::parse(creci)?)));
        // Twice, one of the two would count without anybody choosing which.
        let is_new = account.is_some_and(|(id, creci)| accounts.insert(id, creci).is_none());
        if !is_new {
            return Err("CATALOGUE_WORKSPACES must be empty or a list of items as id:UF-number, each account once".to_string());
        }
    }
    // One registration is of one broker: with two, one of them was not checked.
    if accounts.values().collect::<BTreeSet<_>>().len() < accounts.len() {
        return Err(
            "CATALOGUE_WORKSPACES must not have the same CRECI in two accounts".to_string(),
        );
    }
    Ok(accounts)
}

fn reading_limits(read: impl Fn(&str) -> Option<String>) -> Result<ReadingLimits, String> {
    let number = |name: &str, default: u32| match read(name).filter(|value| !value.is_empty()) {
        None => Ok(default),
        Some(value) => match value.parse::<u32>() {
            Ok(number) if number > 0 => Ok(number),
            _ => Err(format!("{name} must be a whole number above zero")),
        },
    };
    let default = ReadingLimits::default();
    let limits = ReadingLimits {
        pages_per_day: number("CATALOGUE_PAGES_PER_DAY", default.pages_per_day)?,
        shown_per_day: number("CATALOGUE_SHOWN_PER_DAY", default.shown_per_day)?,
        shown_per_30_days: number("CATALOGUE_SHOWN_PER_30_DAYS", default.shown_per_30_days)?,
        opened_per_day: number("CATALOGUE_OPENED_PER_DAY", default.opened_per_day)?,
        opened_per_30_days: number("CATALOGUE_OPENED_PER_30_DAYS", default.opened_per_30_days)?,
    };
    for (name, day, month) in [
        ("SHOWN", limits.shown_per_day, limits.shown_per_30_days),
        ("OPENED", limits.opened_per_day, limits.opened_per_30_days),
    ] {
        if day > month {
            return Err(format!(
                "CATALOGUE_{name}_PER_DAY must not be larger than CATALOGUE_{name}_PER_30_DAYS"
            ));
        }
    }
    Ok(limits)
}

/// `*` is every account whose CRECI our team checked, so without the review it would be nobody: refused.
fn site_accounts(value: &str, has_review: bool) -> Result<SiteAccounts, String> {
    match value.trim() {
        "" => return Ok(SiteAccounts::default()),
        "*" if has_review => return Ok(SiteAccounts::Checked),
        "*" => {
            return Err(
                "BROKER_SITES_WORKSPACES must be a list of account ids while CRECI_REVIEW_ENABLED is off"
                    .to_string(),
            );
        }
        _ => {}
    }
    let ids = value.split(',').map(|id| Uuid::parse_str(id.trim()));
    ids.collect::<Result<_, _>>()
        .map(SiteAccounts::Only)
        .map_err(|_| "BROKER_SITES_WORKSPACES must be empty or a list of account ids".to_string())
}

/// Refused in production until somebody else read the security of its code. The accounts are read also with the
/// switch off, as the ones of the sites.
fn creci_review(
    development: bool,
    enabled: Option<&str>,
    accounts: &str,
) -> Result<Option<CreciReviewAccounts>, String> {
    let is_enabled = is_on("CRECI_REVIEW_ENABLED", enabled)?;
    if is_enabled && !development {
        return Err(
            "CRECI_REVIEW_ENABLED: this version only accepts it when APP_ENV=development"
                .to_string(),
        );
    }
    let accounts = match accounts.trim() {
        "" => None,
        "*" => Some(CreciReviewAccounts::All),
        ids => {
            let ids = ids.split(',').map(|id| Uuid::parse_str(id.trim()));
            let ids = ids.collect::<Result<_, _>>().map_err(|_| {
                "CRECI_REVIEW_WORKSPACES must be * or a list of account ids".to_string()
            })?;
            Some(CreciReviewAccounts::Only(ids))
        }
    };
    match (is_enabled, accounts) {
        (false, _) => Ok(None),
        (true, None) => Err("CRECI_REVIEW_ENABLED needs CRECI_REVIEW_WORKSPACES".to_string()),
        (true, accounts) => Ok(accounts),
    }
}

fn sign_up_open(value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err("SIGN_UP_OPEN must be true or false".to_string()),
    }
}

fn own_account_inviters(value: &str) -> Result<Vec<Uuid>, String> {
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    let ids = value.split(',').map(|id| Uuid::parse_str(id.trim()));
    ids.collect::<Result<_, _>>().map_err(|_| {
        "OWN_ACCOUNT_INVITERS must be empty or account ids separated by commas".to_string()
    })
}

/// Under 180, a typing mistake would erase for good what nobody meant to.
fn retention(name: &str, days: &str) -> Result<Option<Duration>, String> {
    if days.is_empty() {
        return Ok(None);
    }
    match days.parse::<u16>() {
        Ok(days) if days >= 180 => Ok(Some(Duration::days(days.into()))),
        _ => Err(format!(
            "{name} must be empty or a number of days from 180 up"
        )),
    }
}

/// 20 GB for everybody until the disk of the server is measured.
fn photo_space(read: impl Fn(&str) -> Option<String>) -> Result<PhotoSpace, String> {
    let bytes = |name: &str, default: u32| {
        let gigabytes = match read(name).filter(|value| !value.is_empty()) {
            None => Ok(default),
            Some(value) => value
                .parse::<NonZeroU32>()
                .map(NonZeroU32::get)
                .map_err(|_| format!("{name} must be empty or a whole number from 1 up")),
        };
        gigabytes.map(|gigabytes| i64::from(gigabytes) * 1_000_000_000)
    };
    Ok(PhotoSpace {
        account_bytes: bytes("PROPERTY_PHOTOS_MAX_GB", 10)?,
        total_bytes: bytes("PROPERTY_PHOTOS_TOTAL_GB", 20)?,
        disk: Arc::new(ServerDisk),
    })
}

fn upload_limits(read: impl Fn(&str) -> Option<String>) -> Result<UploadLimits, String> {
    let number = |name: &str, default| match read(name).filter(|value| !value.is_empty()) {
        None => Ok(default),
        Some(value) => value
            .parse::<NonZeroUsize>()
            .map(NonZeroUsize::get)
            .map_err(|_| format!("{name} must be empty or a whole number from 1 up")),
    };
    let default = UploadLimits::default();
    let limits = UploadLimits {
        per_person_per_day: number(
            "FILE_UPLOADS_PER_PERSON_PER_DAY",
            default.per_person_per_day,
        )?,
        per_account_per_day: number(
            "FILE_UPLOADS_PER_ACCOUNT_PER_DAY",
            default.per_account_per_day,
        )?,
        photos_per_person_per_hour: number(
            "PROPERTY_PHOTOS_PER_PERSON_PER_HOUR",
            default.photos_per_person_per_hour,
        )?,
        at_once: number("FILE_UPLOADS_AT_ONCE", default.at_once)?,
        at_once_per_account: number(
            "FILE_UPLOADS_AT_ONCE_PER_ACCOUNT",
            default.at_once_per_account,
        )?,
        at_once_per_person: number(
            "FILE_UPLOADS_AT_ONCE_PER_PERSON",
            default.at_once_per_person,
        )?,
        seconds: number("FILE_UPLOAD_SECONDS", default.seconds)?,
    };
    if limits.per_account_per_day <= limits.per_person_per_day
        || limits.at_once_per_account <= limits.at_once_per_person
        || limits.at_once <= limits.at_once_per_account
    {
        return Err(
            "the FILE_UPLOADS_* limits of a person must be below those of an account, and those below the total".into(),
        );
    }
    Ok(limits)
}

fn web_url(value: &str, development: bool) -> Result<String, String> {
    if !is_origin(value, development) {
        return Err("WEB_URL must be the public address of the site, like https://example.com, without a final slash; http only when APP_ENV=development".to_string());
    }
    Ok(value.to_string())
}

fn is_origin(value: &str, development: bool) -> bool {
    value.parse::<Uri>().is_ok_and(|uri| {
        let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
            return false;
        };
        let is_scheme_allowed = scheme == "https" || (development && scheme == "http");
        is_scheme_allowed
            && !authority.host().is_empty()
            && !authority.as_str().contains('@')
            && value == format!("{scheme}://{authority}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_development_value_relaxes_the_checks() {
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
    fn trusted_proxies_is_a_list_of_networks_required_outside_development() {
        assert_eq!(trusted_proxies("", true).unwrap(), vec![]);
        assert!(trusted_proxies("::ffff:10.0.0.0/120", false).is_ok());
        for development in [true, false] {
            let networks = trusted_proxies("172.18.0.0/24, fd00::/64", development);
            assert_eq!(networks.unwrap().len(), 2);
            assert!(trusted_proxies("172.16.0.0/12, caddy", development).is_err());
        }
        for value in [
            "",
            " , ",
            "0.0.0.0/1",
            "10.0.0.0/23",
            "172.18.0.2/32, fd00::/63",
            "::ffff:0.0.0.0/96",
            "::ffff:10.0.0.0/119",
            "::/64",
        ] {
            assert!(trusted_proxies(value, false).is_err(), "{value}");
        }
    }

    #[test]
    fn the_support_address_is_required_outside_development() {
        let support = |value, development| required_email("SUPPORT", value, development);
        assert_eq!(support(" ", true).unwrap(), None);
        assert!(support("suporte@example.com", false).unwrap().is_some());
        for value in ["", " ", "suporte"] {
            assert!(support(value, false).is_err(), "{value}");
        }
    }

    #[test]
    fn the_public_bucket_address_is_https_on_its_own_host_outside_development() {
        let endpoint = |value, development| {
            let internal = "http://rustfs:9000";
            public_endpoint(value, internal, "https://app.example.com", development)
        };
        assert_eq!(endpoint("", true).unwrap(), "http://rustfs:9000");
        assert!(endpoint("http://localhost:9000", true).is_ok());
        assert!(endpoint("https://files.example.com", false).is_ok());
        for value in [
            "",
            "http://files.example.com",
            "https://files.example.com/",
            "files.example.com",
            "https://app.example.com",
            "https://APP.example.com:9000",
        ] {
            assert!(endpoint(value, false).is_err(), "{value}");
        }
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
    fn records_are_kept_for_good_unless_a_number_of_days_is_given() {
        for name in ["PERSON_EVENT_RETENTION_DAYS", "OWNER_NOTICE_RETENTION_DAYS"] {
            assert_eq!(retention(name, ""), Ok(None));
            assert_eq!(retention(name, "180"), Ok(Some(Duration::days(180))));
            for invalid in ["0", "179", "-1", "6 months", "180.5"] {
                let refused = retention(name, invalid).unwrap_err();
                assert!(refused.starts_with(name), "{refused}");
            }
        }
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            let empty = "OWNER_NOTICE_RETENTION_DAYS: ${OWNER_NOTICE_RETENTION_DAYS:-}\n";
            assert!(compose.contains(empty));
        }
    }

    #[test]
    fn the_space_of_photos_is_in_whole_gigabytes() {
        let space = |value: &str| photo_space(|_| Some(value.to_string()));
        let default = space("").ok().unwrap();
        assert_eq!(
            (default.account_bytes, default.total_bytes),
            (10_000_000_000, 20_000_000_000)
        );
        assert_eq!(space("35").ok().unwrap().total_bytes, 35_000_000_000);
        for invalid in ["0", "-1", "1.5", "10 GB"] {
            assert!(space(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn one_person_never_has_the_whole_limit_of_uploads() {
        let limits = |set: &[(&str, &str)]| {
            upload_limits(|name| {
                let found = set.iter().find(|(key, _)| *key == name)?;
                Some(found.1.to_string())
            })
        };
        let person = "FILE_UPLOADS_PER_PERSON_PER_DAY";
        let account = "FILE_UPLOADS_PER_ACCOUNT_PER_DAY";
        assert_eq!(limits(&[]), Ok(UploadLimits::default()));
        assert_eq!(limits(&[(person, "")]), Ok(UploadLimits::default()));
        let raised = limits(&[(person, "1000"), (account, "1001")]).unwrap();
        assert_eq!(raised.per_person_per_day, 1_000);
        assert_eq!(raised.per_account_per_day, 1_001);
        for set in [
            [(person, "0"), (account, "")],
            [(person, "muitos"), (account, "")],
            [(person, "1000"), (account, "1000")],
            [("FILE_UPLOADS_AT_ONCE", "3"), (account, "")],
            [("FILE_UPLOADS_AT_ONCE_PER_ACCOUNT", "2"), (account, "")],
            [("FILE_UPLOAD_SECONDS", "0"), (account, "")],
        ] {
            assert!(limits(&set).is_err(), "{set:?}");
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
    fn sign_up_is_open_unless_closed_exactly() {
        for value in [None, Some("true")] {
            assert_eq!(sign_up_open(value), Ok(true), "{value:?}");
        }
        assert_eq!(sign_up_open(Some("false")), Ok(false));
        for value in ["", " ", "0", "FALSE", "off", " false"] {
            assert!(sign_up_open(Some(value)).is_err(), "{value}");
        }
    }

    #[test]
    fn who_invites_to_create_an_account_is_an_optional_list_of_account_ids() {
        for everybody in ["", " "] {
            assert_eq!(own_account_inviters(everybody), Ok(Vec::new()));
        }
        let [one, two] = [1, 2].map(Uuid::from_u128);
        assert_eq!(own_account_inviters(&one.to_string()), Ok(vec![one]));
        let list = format!(" {one}, {two} ");
        assert_eq!(own_account_inviters(&list), Ok(vec![one, two]));
        for wrong in [",", "*", "ana@example.com", "019b", &format!("{one},")] {
            assert_eq!(
                own_account_inviters(wrong).unwrap_err(),
                "OWN_ACCOUNT_INVITERS must be empty or account ids separated by commas",
                "{wrong}"
            );
        }
        let compose = include_str!("../../../deploy/compose.prod.yml");
        let dev = include_str!("../../../deploy/compose.dev.yml");
        for compose in [compose, dev] {
            assert!(compose.contains("OWN_ACCOUNT_INVITERS: ${OWN_ACCOUNT_INVITERS:-}"));
        }
    }

    #[test]
    fn a_deploy_stops_when_nobody_said_whether_the_sign_up_is_open() {
        let compose = include_str!("../../../deploy/compose.prod.yml");
        assert!(compose.contains("SIGN_UP_OPEN: ${SIGN_UP_OPEN:?}"));
        let development = include_str!("../../../deploy/compose.dev.yml");
        assert!(development.contains("SIGN_UP_OPEN: ${SIGN_UP_OPEN-true}"));
    }

    #[test]
    fn the_properties_of_an_agency_are_off_and_only_turned_on_in_development() {
        for development in [true, false] {
            for off in [None, Some(""), Some("false")] {
                assert_eq!(agency_properties_enabled(development, off), Ok(false));
            }
            for wrong in ["1", "TRUE", " true"] {
                assert!(agency_properties_enabled(development, Some(wrong)).is_err());
            }
        }
        assert_eq!(agency_properties_enabled(true, Some("true")), Ok(true));
        let refused = agency_properties_enabled(false, Some("true")).unwrap_err();
        assert!(refused.contains("APP_ENV=development"), "{refused}");
    }

    #[test]
    fn no_agency_is_created_while_nobody_can_leave_it() {
        for off in [None, Some(""), Some("false")] {
            assert_eq!(departures_enabled(false, false, off), Ok(false));
            assert_eq!(departures_enabled(true, true, off), Ok(false));
            assert!(departures_enabled(false, true, off).is_err(), "{off:?}");
        }
        for agency_creation in [true, false] {
            let on = departures_enabled(false, agency_creation, Some("true"));
            assert_eq!(on, Ok(true), "turned on, it needs nothing else");
        }
        assert!(departures_enabled(true, false, Some("1")).is_err());
    }

    #[test]
    fn the_terms_of_a_departure_are_off_in_order_and_only_in_development() {
        let on = Some("true");
        for off in [None, Some(""), Some("false")] {
            for development in [true, false] {
                let switches = |packages| departure_switches(development, packages, off, off);
                assert_eq!(switches(off), Ok(DepartureSwitches::default()));
                assert!(switches(on).unwrap().packages);
            }
        }
        let originals = departure_switches(true, on, None, on).unwrap();
        assert!(originals.originals && !originals.waits);
        assert!(departure_switches(true, on, on, on).unwrap().waits);
        for (development, packages, waits, originals, says) in [
            (true, on, on, None, "needs DEPARTURE_ORIGINALS_TERM_ENABLED"),
            (true, None, on, on, "needs DEPARTURE_PACKAGES_ENABLED"),
            (true, None, None, on, "needs DEPARTURE_PACKAGES_ENABLED"),
            (false, on, None, on, "APP_ENV=development"),
            (false, on, on, on, "APP_ENV=development"),
        ] {
            let error = departure_switches(development, packages, waits, originals).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
        for value in ["1", "TRUE", " true"].map(Some) {
            for [packages, waits, originals] in [
                [value, None, None],
                [None, value, None],
                [None, None, value],
            ] {
                let error = departure_switches(true, packages, waits, originals).unwrap_err();
                assert!(error.contains("must be true or false"), "{error}");
            }
        }
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            for name in [
                "DEPARTURE_PACKAGES_ENABLED",
                "DEPARTURE_WAIT_TERM_ENABLED",
                "DEPARTURE_ORIGINALS_TERM_ENABLED",
            ] {
                assert!(compose.contains(&format!("{name}: ${{{name}:-false}}")));
            }
        }
    }

    #[test]
    fn a_site_is_only_for_the_accounts_of_the_list() {
        let [one, other] = [Uuid::from_u128(1), Uuid::from_u128(2)];
        let read = |enabled: &str, accounts: Option<&str>| {
            site_switches(true, |name| match name {
                "BROKER_SITES_ENABLED" => Some(enabled.to_string()),
                "BROKER_SITES_WORKSPACES" => accounts.map(String::from),
                _ => None,
            })
        };
        let only = |ids: &[Uuid]| SiteAccounts::Only(ids.iter().copied().collect());
        let accounts = |value| read("false", value).map(|switches| switches.accounts);

        for nobody in [None, Some(""), Some("  ")] {
            assert_eq!(accounts(nobody), Ok(only(&[])), "{nobody:?}");
        }
        let list = format!("{one}");
        assert_eq!(accounts(Some(&list)), Ok(only(&[one])));
        let list = format!(" {one} ,{other} ");
        assert_eq!(accounts(Some(&list)), Ok(only(&[one, other])));

        for wrong in [
            "*".to_string(),
            format!("*,{one}"),
            format!("{one}, *"),
            "**".to_string(),
            "conta".to_string(),
            format!("{one},"),
            format!(",{one}"),
            format!("{one},,{other}"),
            format!("{one} {other}"),
        ] {
            for enabled in ["false", "true"] {
                let error = read(enabled, Some(&wrong)).unwrap_err();
                assert!(error.starts_with("BROKER_SITES_WORKSPACES must"), "{error}");
                for value in ["*", "conta", &one.to_string()] {
                    assert!(!error.contains(value), "{error}");
                }
            }
        }
    }

    #[test]
    fn every_checked_account_has_a_site_only_with_the_review_on() {
        let read = |review: Option<&str>, accounts: &str| {
            site_switches(true, |name| match name {
                "CRECI_REVIEW_ENABLED" => review.map(String::from),
                "BROKER_SITES_WORKSPACES" => Some(accounts.to_string()),
                _ => None,
            })
            .map(|switches| switches.accounts)
        };
        assert_eq!(read(Some("true"), " * "), Ok(SiteAccounts::Checked));
        let one = Uuid::from_u128(1);
        for review in [None, Some("false"), Some("true")] {
            let only = SiteAccounts::Only([one].into());
            assert_eq!(read(review, &one.to_string()), Ok(only), "{review:?}");
            assert_eq!(read(review, ""), Ok(SiteAccounts::default()));
            assert!(read(review, &format!("*,{one}")).is_err());
        }
        for off in [None, Some(""), Some("false")] {
            let error = read(off, "*").unwrap_err();
            assert!(error.contains("CRECI_REVIEW_ENABLED is off"), "{error}");
        }
        assert!(read(Some("yes"), "").is_err());
    }

    #[test]
    fn the_site_is_off_and_only_turned_on_in_development() {
        let read = |name: &'static str, value: &str| {
            site_switches(false, |asked| (asked == name).then(|| value.to_string()))
        };
        for off in ["", "false"] {
            let switches = read("BROKER_SITES_ENABLED", off).unwrap();
            assert!(!switches.is_enabled && !switches.is_indexed);
        }
        let refused = read("BROKER_SITES_ENABLED", "true").unwrap_err();
        assert!(refused.contains("APP_ENV=development"), "{refused}");
        let on = |name: &str| (name == "BROKER_SITES_ENABLED").then(|| "true".to_string());
        assert!(site_switches(true, on).unwrap().is_enabled);
        assert!(read("BROKER_SITES_INDEXED", "true").unwrap().is_indexed);
        for name in ["BROKER_SITES_ENABLED", "BROKER_SITES_INDEXED"] {
            let error = read(name, "yes").unwrap_err();
            assert_eq!(error, format!("{name} must be true or false"));
        }
    }

    #[test]
    fn the_catalogue_is_off_and_only_turned_on_in_development() {
        let read = |development, value: &str| {
            catalogue_switches(development, |asked| {
                (asked == "CATALOGUE_ENABLED").then(|| value.to_string())
            })
        };
        for off in ["", "false"] {
            assert_eq!(read(false, off), Ok(CatalogueSwitches::default()));
        }
        let refused = read(false, "true").unwrap_err();
        assert!(refused.contains("APP_ENV=development"), "{refused}");
        assert!(read(true, "true").unwrap().is_enabled);
        for development in [false, true] {
            let error = read(development, "yes").unwrap_err();
            assert_eq!(error, "CATALOGUE_ENABLED must be true or false");
        }
    }

    #[test]
    fn an_account_enters_the_catalogue_with_the_creci_that_was_checked() {
        let [one, other] = [Uuid::from_u128(1), Uuid::from_u128(2)];
        let read = |value: &str| {
            catalogue_switches(false, |asked| {
                (asked == "CATALOGUE_WORKSPACES").then(|| value.to_string())
            })
            .map(|switches| switches.accounts)
        };
        let creci = |value| Creci::parse(value).unwrap();
        assert_eq!(read(""), Ok(BTreeMap::new()));
        assert_eq!(read("  "), Ok(BTreeMap::new()));
        let two = format!(" {one}:GO-00001 ,{other}:SP-11111-J ");
        let expected = BTreeMap::from([(one, creci("GO-00001")), (other, creci("SP-11111-J"))]);
        assert_eq!(read(&two), Ok(expected));

        for wrong in [
            "*".to_string(),
            format!("*,{one}:GO-00001"),
            "*:GO-00001".to_string(),
            one.to_string(),
            format!("{one}:"),
            format!("{one}:00001"),
            format!("{one}:GO"),
            format!("{one}:GO-00001,"),
            format!("{one}:GO-00001,{one}:GO-00001"),
            format!("{one}:GO-00001,{one}:GO-11111"),
            format!("{one}:GO-00001,{other}:go-0.001"),
        ] {
            let error = read(&wrong).unwrap_err();
            assert!(error.starts_with("CATALOGUE_WORKSPACES must"), "{error}");
            assert!(!error.contains(&one.to_string()) && !error.contains("00001"));
        }
    }

    #[test]
    fn the_numbers_of_the_catalogue_have_a_default_and_never_make_no_sense() {
        let read = |set: &[(&str, &str)]| {
            catalogue_switches(false, |asked| {
                let found = set.iter().find(|(name, _)| *name == asked);
                found.map(|(_, value)| value.to_string())
            })
            .map(|switches| switches.limits)
        };
        assert_eq!(read(&[]), Ok(ReadingLimits::default()));
        assert_eq!(read(&[("CATALOGUE_PAGES_PER_DAY", "")]), read(&[]));
        let limits = read(&[
            ("CATALOGUE_PAGES_PER_DAY", "1"),
            ("CATALOGUE_SHOWN_PER_DAY", "2"),
            ("CATALOGUE_SHOWN_PER_30_DAYS", "2"),
            ("CATALOGUE_OPENED_PER_DAY", "3"),
            ("CATALOGUE_OPENED_PER_30_DAYS", "4"),
        ]);
        let expected = ReadingLimits {
            pages_per_day: 1,
            shown_per_day: 2,
            shown_per_30_days: 2,
            opened_per_day: 3,
            opened_per_30_days: 4,
        };
        assert_eq!(limits, Ok(expected));
        for name in [
            "CATALOGUE_PAGES_PER_DAY",
            "CATALOGUE_SHOWN_PER_DAY",
            "CATALOGUE_SHOWN_PER_30_DAYS",
            "CATALOGUE_OPENED_PER_DAY",
            "CATALOGUE_OPENED_PER_30_DAYS",
        ] {
            for wrong in ["0", "-1", "muitos", "1.5", " 5"] {
                let error = read(&[(name, wrong)]).unwrap_err();
                assert_eq!(error, format!("{name} must be a whole number above zero"));
            }
        }
        for (name, value) in [
            ("CATALOGUE_SHOWN_PER_DAY", "3001"),
            ("CATALOGUE_SHOWN_PER_30_DAYS", "299"),
            ("CATALOGUE_OPENED_PER_DAY", "401"),
            ("CATALOGUE_OPENED_PER_30_DAYS", "59"),
        ] {
            let error = read(&[(name, value)]).unwrap_err();
            assert!(error.contains("must not be larger than"), "{name}: {error}");
        }
    }

    #[test]
    fn compose_gives_the_catalogue_to_the_api_turned_off() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("CATALOGUE_ENABLED: ${CATALOGUE_ENABLED:-false}"));
            for name in [
                "CATALOGUE_WORKSPACES",
                "CATALOGUE_PAGES_PER_DAY",
                "CATALOGUE_SHOWN_PER_DAY",
                "CATALOGUE_SHOWN_PER_30_DAYS",
                "CATALOGUE_OPENED_PER_DAY",
                "CATALOGUE_OPENED_PER_30_DAYS",
            ] {
                assert!(
                    compose.contains(&format!("{name}: ${{{name}:-}}")),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn the_creci_review_is_off_and_only_turned_on_in_development_with_its_accounts() {
        let on = Some("true");
        let [one, other] = [Uuid::from_u128(1), Uuid::from_u128(2)];
        let list = format!(" {one} ,{other} ");
        for off in [None, Some(""), Some("false")] {
            for accounts in ["", "*", &list] {
                assert_eq!(creci_review(false, off, accounts), Ok(None), "{off:?}");
            }
        }
        let all = Ok(Some(CreciReviewAccounts::All));
        assert_eq!(creci_review(true, on, "*"), all);
        let only = Ok(Some(CreciReviewAccounts::Only([one, other].into())));
        assert_eq!(creci_review(true, on, &list), only);

        for (enabled, accounts, says) in [
            (on, "", "needs CRECI_REVIEW_WORKSPACES"),
            (on, " ", "needs CRECI_REVIEW_WORKSPACES"),
            (Some("1"), "*", "CRECI_REVIEW_ENABLED must be true or false"),
            (on, "conta", "CRECI_REVIEW_WORKSPACES must be"),
            (None, "conta", "CRECI_REVIEW_WORKSPACES must be"),
            (None, "*,conta", "CRECI_REVIEW_WORKSPACES must be"),
            (None, ",", "CRECI_REVIEW_WORKSPACES must be"),
        ] {
            let error = creci_review(true, enabled, accounts).unwrap_err();
            assert!(error.contains(says) && !error.contains("conta"), "{error}");
        }
        let refused = creci_review(false, on, "*").unwrap_err();
        assert!(refused.contains("APP_ENV=development"), "{refused}");
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("CRECI_REVIEW_ENABLED: ${CRECI_REVIEW_ENABLED:-false}\n"));
            assert!(compose.contains("CRECI_REVIEW_WORKSPACES: ${CRECI_REVIEW_WORKSPACES:-}\n"));
        }
    }

    #[test]
    fn the_referrals_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("REFERRALS_ENABLED: ${REFERRALS_ENABLED:-false}"));
        }
        assert!(include_str!("../../../.env.example").contains("\nREFERRALS_ENABLED=false\n"));
    }

    #[test]
    fn the_visits_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains(" VISITS_ENABLED: ${VISITS_ENABLED:-false}"));
            let of_property = "PROPERTY_VISITS_ENABLED: ${PROPERTY_VISITS_ENABLED:-false}";
            assert!(compose.contains(of_property));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nVISITS_ENABLED=false\n"));
        assert!(example.contains("\nPROPERTY_VISITS_ENABLED=false\n"));
    }

    #[test]
    fn the_rental_funnel_is_off_until_somebody_turns_it_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains(" RENT_FUNNEL_ENABLED: ${RENT_FUNNEL_ENABLED:-false}"));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nRENT_FUNNEL_ENABLED=false\n"));
    }

    #[test]
    fn the_search_by_the_owner_is_off_until_somebody_turns_it_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("OWNER_SEARCH_ENABLED: ${OWNER_SEARCH_ENABLED:-false}"));
        }
        assert!(include_str!("../../../.env.example").contains("\nOWNER_SEARCH_ENABLED=false\n"));
    }

    #[test]
    fn the_charges_that_enter_by_themselves_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("AUTO_CHARGES_ENABLED: ${AUTO_CHARGES_ENABLED:-false}"));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nAUTO_CHARGES_ENABLED=false\n"));
    }

    #[test]
    fn the_balances_of_the_accounts_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(
                compose.contains("ACCOUNT_BALANCES_ENABLED: ${ACCOUNT_BALANCES_ENABLED:-false}")
            );
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nACCOUNT_BALANCES_ENABLED=false\n"));
    }

    #[test]
    fn undoing_an_import_is_off_until_somebody_turns_it_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("UNDO_IMPORT_ENABLED: ${UNDO_IMPORT_ENABLED:-false}"));
        }
        assert!(include_str!("../../../.env.example").contains("\nUNDO_IMPORT_ENABLED=false\n"));
    }

    #[test]
    fn the_match_with_properties_is_off_until_somebody_turns_it_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("PROPERTY_MATCH_ENABLED: ${PROPERTY_MATCH_ENABLED:-false}"));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nPROPERTY_MATCH_ENABLED=false\n"));
    }

    #[test]
    fn the_proposals_and_the_fee_of_the_authorization_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            for name in [
                "PROPOSALS_ENABLED",
                "RENT_FUNNEL_ENABLED",
                "PROPOSALS_ON_HOME_ENABLED",
                "AUTHORIZATION_FEE_HINT_ENABLED",
            ] {
                assert!(
                    compose.contains(&format!("\n      {name}: ${{{name}:-false}}\n")),
                    "{name}"
                );
                let example = include_str!("../../../.env.example");
                assert!(example.contains(&format!("\n{name}=false\n")), "{name}");
            }
        }
    }

    #[test]
    fn the_extra_fields_of_the_contracts_are_off_until_somebody_turns_them_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains(
                "CONTRACT_EXTRA_FIELDS_ENABLED: ${CONTRACT_EXTRA_FIELDS_ENABLED:-false}"
            ));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nCONTRACT_EXTRA_FIELDS_ENABLED=false\n"));
    }

    #[test]
    fn the_morning_email_is_off_until_somebody_turns_it_on() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            assert!(compose.contains("MORNING_EMAIL_ENABLED: ${MORNING_EMAIL_ENABLED:-false}"));
        }
        let example = include_str!("../../../.env.example");
        assert!(example.contains("\nMORNING_EMAIL_ENABLED=false\n"));
    }

    #[test]
    fn a_switch_is_off_unless_turned_on_and_a_wrong_value_names_it() {
        for off in [None, Some(""), Some("false")] {
            assert_eq!(is_on("PROPERTIES_ENABLED", off), Ok(false), "{off:?}");
        }
        assert_eq!(is_on("PROPERTIES_ENABLED", Some("true")), Ok(true));
        for wrong in ["1", "True", "TRUE", "on", " true", "true "] {
            let refused = is_on("PROPERTIES_ENABLED", Some(wrong)).unwrap_err();
            assert_eq!(refused, "PROPERTIES_ENABLED must be true or false");
        }
    }

    #[test]
    fn compose_says_where_the_api_is_to_the_server_of_the_pages() {
        for compose in [
            include_str!("../../../deploy/compose.dev.yml"),
            include_str!("../../../deploy/compose.prod.yml"),
        ] {
            let web = compose.split("frontend\n").nth(1).unwrap();
            assert!(web.contains("\n      API_INTERNAL_URL: http://imobflix-api:8080\n"));
            // With that name, Next writes it in what goes to the browser.
            assert!(!compose.contains("NEXT_PUBLIC_API"));
        }
    }

    /// The server of the pages repeats who the visitor is: without this, all of them share one limit.
    #[test]
    fn compose_trusts_only_the_proxy_and_the_server_of_the_pages() {
        for (compose, agency) in [
            (include_str!("../../../deploy/compose.prod.yml"), ""),
            (include_str!("../../../deploy/compose.dev.yml"), ""),
            (
                include_str!("../../../deploy/compose.e2e.yml"),
                include_str!("../../../deploy/compose.e2e-agency.yml"),
            ),
        ] {
            let values = |text: &str, key: &str| -> Vec<String> {
                text.lines()
                    .filter_map(|line| line.trim().strip_prefix(key).map(str::to_string))
                    .collect()
            };
            let mut fixed = values(compose, "ipv4_address: ");
            fixed.sort();
            assert_eq!(fixed.len(), 2);
            let trusted = [compose, agency].map(|text| values(text, "TRUSTED_PROXIES: "));
            assert!(!trusted[0].is_empty());
            for list in trusted.iter().flatten() {
                let list = trusted_proxies(list, false).unwrap();
                assert!(list.iter().all(|network| network.prefix_len() == 32));
                let list: Vec<String> = list.iter().map(|net| net.addr().to_string()).collect();
                assert_eq!(list, fixed);
            }
        }
    }

    #[test]
    fn compose_leaves_every_key_off_in_production() {
        let compose = include_str!("../../../deploy/compose.prod.yml");
        let keys: Vec<&str> = compose
            .lines()
            .filter_map(|line| line.trim().split_once(": "))
            .filter(|(name, value)| name.ends_with("_ENABLED") && value.starts_with("${"))
            .map(|(name, value)| {
                assert_eq!(value, format!("${{{name}:-false}}"));
                name
            })
            .collect();
        for name in [
            "AGENCY_CREATION_ENABLED",
            "DEPARTURES_ENABLED",
            "PROPERTIES_ENABLED",
            "DEVELOPMENTS_ENABLED",
            "DEVELOPMENT_UNITS_ENABLED",
            "RENTAL_MONTHS_ENABLED",
            "AD_TEXTS_ENABLED",
            "RENTAL_FEES_ENABLED",
            "TRANSFER_SHARES_ENABLED",
            "PROPERTY_VISITS_ENABLED",
            "OWNER_SEARCH_ENABLED",
            "CONTRACT_TEMPLATES_ENABLED",
            "CONTRACT_EXTRA_FIELDS_ENABLED",
        ] {
            assert!(keys.contains(&name), "{name}");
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
