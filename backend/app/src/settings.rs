use auth::AuthConfig;
use customers::DepartureSwitches;
use properties::PhotoSpace;

/// What counts after the defaults and what each switch depends on: a misspelled name never reaches the API, and only
/// shows here. Field by field: never a key, a password, an address or an e-mail.
pub fn log(auth: &AuthConfig, departures: DepartureSwitches, photos: &PhotoSpace, has_chat: bool) {
    let on = |is_on: bool| if is_on { "on" } else { "off" };
    let gigabytes = |bytes: i64| bytes / 1_000_000_000;
    let of_properties = |is_on: bool| on(auth.properties_enabled && is_on);
    tracing::info!(
        sign_up = if auth.sign_up_open { "open" } else { "closed" },
        terms = %auth.terms,
        properties = on(auth.properties_enabled),
        developments = of_properties(auth.developments_enabled),
        rental_months = of_properties(auth.rental_months_enabled),
        agency_properties = of_properties(auth.agency_properties_enabled),
        agency_creation = on(auth.agency_creation_enabled),
        departures = on(auth.departures_enabled),
        departure_packages = on(departures.packages),
        departure_originals_term = on(departures.originals),
        departure_wait_term = on(departures.waits),
        chat = on(has_chat),
        person_events_kept_days = %auth
            .person_event_retention
            .map_or("all".into(), |term| term.whole_days().to_string()),
        photos_gb_per_account = gigabytes(photos.account_bytes),
        photos_gb_total = gigabytes(photos.total_bytes),
        "settings in force"
    );
}
