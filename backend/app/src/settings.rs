use auth::{AuthConfig, CreciReviewAccounts};
use catalogue::CatalogueSwitches;
use customers::DepartureSwitches;
use properties::PhotoSpace;
use sites::{SiteAccounts, SiteSwitches};
use sqlx::PgPool;
use time::Duration;

/// What the guide of the deploy asks about the server, as the API itself sees it.
#[derive(Default)]
pub struct Server {
    pub database: Option<Database>,
    pub open_files: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct Database {
    pub role: String,
    /// Or one that skips the row security, creates roles or creates databases.
    pub is_superuser: bool,
    pub rewrites_audit: bool,
    pub log_verbosity: String,
    /// Of the last hour, so that the ones from before a change in the proxy do not hide that it broke.
    /// The hash of an address changes with the limit, so only the ones of one limit are counted together.
    pub visitor_addresses: i64,
    /// Who confirmed the e-mail and the phone, in any order. Without who was removed, as in the next one.
    pub people_ready: i64,
    pub people_unfinished: i64,
}

impl Server {
    /// Never a reason not to start: what could not be read stays out of the line.
    pub async fn read(pool: &PgPool) -> Self {
        let database = sqlx::query_as(
            "SELECT rolname::text AS role, \
             rolsuper OR rolbypassrls OR rolcreaterole OR rolcreatedb AS is_superuser, \
             has_table_privilege(current_user, 'audit.records', 'UPDATE, DELETE') AS rewrites_audit, \
             current_setting('log_error_verbosity') AS log_verbosity, \
             (SELECT coalesce(max(addresses), 0) FROM (SELECT count(*) AS addresses FROM auth.rate_limits \
             WHERE scope LIKE '%\\_per\\_ip' \
             AND EXISTS (SELECT FROM unnest(hits) AS hit WHERE hit > now() - interval '1 hour') GROUP BY scope) AS of_each_limit) AS visitor_addresses, \
             (SELECT count(*) FROM auth.users WHERE deleted_at IS NULL \
             AND email_verified_at IS NOT NULL AND phone_verified_at IS NOT NULL) AS people_ready, \
             (SELECT count(*) FROM auth.users WHERE deleted_at IS NULL \
             AND (email_verified_at IS NULL OR phone_verified_at IS NULL)) AS people_unfinished \
             FROM pg_roles WHERE rolname = current_user",
        )
        .fetch_one(pool)
        .await
        .inspect_err(|error| tracing::warn!(%error, "the settings of the database were not read"))
        .ok();
        let limits = std::fs::read_to_string("/proc/self/limits").unwrap_or_default();
        Self {
            database,
            open_files: open_files(&limits),
        }
    }
}

/// The first of its two numbers, the one in force.
fn open_files(limits: &str) -> Option<String> {
    let line = limits
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))?;
    line.split_whitespace().next().map(Into::into)
}

/// What counts after the defaults and what each switch depends on: a misspelled name never reaches the API, and only
/// shows here. Field by field: never a key, a password, an address or an e-mail.
#[expect(
    clippy::too_many_arguments,
    reason = "each switch comes from the part that reads it"
)]
pub fn log(
    auth: &AuthConfig,
    departures: DepartureSwitches,
    referrals_enabled: bool,
    owner_notice_retention: Option<Duration>,
    photos: &PhotoSpace,
    has_chat: bool,
    has_push: bool,
    sites: &SiteSwitches,
    catalogue: &CatalogueSwitches,
    server: &Server,
) {
    let database = server.database.as_ref();
    let on = |is_on: bool| if is_on { "on" } else { "off" };
    let kept_days =
        |term: Option<Duration>| term.map_or("all".into(), |term| term.whole_days().to_string());
    let gigabytes = |bytes: i64| bytes / 1_000_000_000;
    // In words: a misspelled name of the variable gives this same answer.
    let inviters = auth.only_own_account_inviters().map_or_else(
        || "all individual accounts".into(),
        |accounts| accounts.len().to_string(),
    );
    if auth.own_account_inviters.is_empty() {
        tracing::info!(
            "OWN_ACCOUNT_INVITERS is not set: every individual account may invite somebody to create an account of their own"
        );
    }
    let creci_review = match &auth.creci_review {
        None => "off".to_string(),
        Some(CreciReviewAccounts::All) => "all individual accounts".to_string(),
        Some(CreciReviewAccounts::Only(accounts)) => format!("{} accounts", accounts.len()),
    };
    let site_accounts = match &sites.accounts {
        SiteAccounts::Only(accounts) => accounts.len().to_string(),
        SiteAccounts::Checked => "checked".to_string(),
    };
    let of_properties = |is_on: bool| on(auth.properties_enabled && is_on);
    // The line comes before that round, which may leave it off.
    let catalogue_is = match of_properties(catalogue.is_enabled) {
        "on" => "after its first round",
        off => off,
    };
    tracing::info!(
        sign_up = if auth.sign_up_open { "open" } else { "closed" },
        own_account_inviters = inviters.as_str(),
        terms = %auth.terms,
        properties = on(auth.properties_enabled),
        developments = of_properties(auth.developments_enabled),
        development_units = of_properties(auth.developments_enabled && auth.development_units_enabled),
        rental_months = of_properties(auth.rental_months_enabled),
        ad_texts = of_properties(auth.ad_texts_enabled),
        rental_fees = of_properties(auth.rental_months_enabled && auth.rental_fees_enabled),
        transfer_shares = of_properties(auth.rental_months_enabled && auth.transfer_shares_enabled),
        agency_properties = of_properties(auth.agency_properties_enabled),
        contract_templates = on(auth.contract_templates_enabled),
        contract_extra_fields = on(auth.contract_templates_enabled && auth.contract_extra_fields_enabled),
        agency_creation = on(auth.agency_creation_enabled),
        departures = on(auth.departures_enabled),
        departure_packages = on(departures.packages),
        departure_originals_term = on(departures.originals),
        departure_wait_term = on(departures.waits),
        referrals = on(referrals_enabled),
        visits = on(auth.visits_enabled),
        property_visits = of_properties(auth.visits_enabled && auth.property_visits_enabled),
        owner_search = of_properties(auth.owner_search_enabled),
        account_balances = on(auth.account_balances_enabled),
        undo_import = on(auth.undo_import_enabled),
        auto_charges = on(auth.auto_charges_enabled),
        property_match = of_properties(auth.property_match_enabled),
        proposals = on(auth.proposals_enabled),
        rent_funnel = on(auth.rent_funnel_enabled),
        proposals_on_home = on(auth.proposals_enabled && auth.proposals_on_home_enabled),
        authorization_fee_hint = of_properties(auth.authorization_fee_hint_enabled),
        morning_email = on(auth.morning_email_enabled),
        account_export = on(auth.account_export_enabled),
        chat = on(has_chat),
        notices_to_devices = on(has_push),
        broker_sites = of_properties(sites.is_enabled),
        broker_sites_accounts = %site_accounts,
        broker_sites_indexed = of_properties(sites.is_enabled && sites.is_indexed),
        creci_review = creci_review.as_str(),
        catalogue = catalogue_is,
        catalogue_accounts = catalogue.accounts.len(),
        person_events_kept_days = %kept_days(auth.person_event_retention),
        owner_notices_kept_days = %kept_days(owner_notice_retention),
        photos_gb_per_account = gigabytes(photos.account_bytes),
        photos_gb_total = gigabytes(photos.total_bytes),
        database_role = database.map(|database| database.role.as_str()),
        database_role_is_superuser = database.map(|database| database.is_superuser),
        database_role_rewrites_audit = database.map(|database| database.rewrites_audit),
        database_log = database.map(|database| database.log_verbosity.as_str()),
        visitor_addresses = database.map(|database| database.visitor_addresses),
        people_ready = database.map(|database| database.people_ready),
        people_unfinished = database.map(|database| database.people_unfinished),
        open_files = server.open_files.as_deref(),
        "settings in force"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_in_force_is_the_first_number() {
        let limits = "Limit                     Soft Limit           Hard Limit           Units     \n\
                      Max processes             unlimited            unlimited            processes \n\
                      Max open files            1024                 524288               files     \n";
        assert_eq!(open_files(limits).as_deref(), Some("1024"));
        assert_eq!(open_files(""), None);
    }
}
