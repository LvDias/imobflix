use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};

use crate::application::ports::{HashPurpose, Secrets};
use crate::enterprise::value_objects::Email;

pub const KNOWN_BROWSER_COOKIE: &str = "known_browser";
/// Longer than any session, so that it is still there when the person has to sign in again.
pub const KNOWN_BROWSER_LIFETIME: Duration = Duration::days(180);

const PURPOSE: HashPurpose<'static> = HashPurpose::Flow(KNOWN_BROWSER_COOKIE);

/// For a browser where the password of this e-mail was right, or was replaced. It signs nobody in, and is over when the
/// password changes.
pub fn issue(
    secrets: &dyn Secrets,
    email: &Email,
    password_hash: &str,
    now: OffsetDateTime,
) -> Result<String, UseCaseError> {
    let expires_at = (now + KNOWN_BROWSER_LIFETIME).unix_timestamp();
    let claim = format!("{}.{expires_at}", secrets.generate_token()?);
    let signature = secrets.hash(PURPOSE, &signed(&claim, email, password_hash));
    Ok(format!("{claim}.{signature}"))
}

/// Whose failures by e-mail are counted together: each known browser has its own count, and all the others share one.
pub fn limit_subject(
    secrets: &dyn Secrets,
    email: &Email,
    password_hash: Option<&str>,
    cookie: Option<&str>,
    now: OffsetDateTime,
) -> String {
    cookie
        .zip(password_hash)
        .and_then(|(cookie, password_hash)| known(secrets, email, password_hash, cookie, now))
        .map_or_else(
            || email.normalized().to_string(),
            |claim| bound(claim, email),
        )
}

fn known<'a>(
    secrets: &dyn Secrets,
    email: &Email,
    password_hash: &str,
    cookie: &'a str,
    now: OffsetDateTime,
) -> Option<&'a str> {
    let (claim, signature) = cookie.rsplit_once('.')?;
    if !secrets.verify(PURPOSE, &signed(claim, email, password_hash), signature) {
        return None;
    }
    let expires_at: i64 = claim.rsplit_once('.')?.1.parse().ok()?;
    (now.unix_timestamp() < expires_at).then_some(claim)
}

fn bound(claim: &str, email: &Email) -> String {
    format!("{}|{claim}", email.normalized())
}

fn signed(claim: &str, email: &Email, password_hash: &str) -> String {
    format!("{}|{password_hash}", bound(claim, email))
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::test_support::secrets;

    #[test]
    fn only_a_valid_cookie_of_the_same_email_and_password_has_a_count_of_its_own() {
        let secrets = secrets();
        let email = |address| Email::parse(address).unwrap();
        let ana = email("ana@example.com");
        let now = clock::now();
        let cookie = issue(secrets.as_ref(), &ana, "hash", now).unwrap();
        let another = issue(secrets.as_ref(), &ana, "hash", now).unwrap();
        let subject = |email: &Email, cookie: Option<&str>, at| {
            limit_subject(secrets.as_ref(), email, Some("hash"), cookie, at)
        };

        let own = subject(&ana, Some(&cookie), now);
        assert_eq!(own, subject(&email("ANA@example.com"), Some(&cookie), now));
        assert_ne!(own, subject(&ana, Some(&another), now));
        assert_ne!(own, "ana@example.com");

        let later = now + KNOWN_BROWSER_LIFETIME;
        assert_eq!(
            own,
            subject(&ana, Some(&cookie), later - Duration::SECOND * 2)
        );
        let longer = cookie.replacen('.', ".9", 1);
        for (cookie, at) in [
            (None, now),
            (Some(""), now),
            (Some("a.b.c"), now),
            (Some(&cookie[1..]), now),
            (Some(&longer), now),
            (Some(&cookie), later),
        ] {
            assert_eq!(subject(&ana, cookie, at), "ana@example.com", "{cookie:?}");
        }
        assert_eq!(
            subject(&email("bia@example.com"), Some(&cookie), now),
            "bia@example.com"
        );
        for password_hash in [Some("another hash"), None] {
            let after = limit_subject(secrets.as_ref(), &ana, password_hash, Some(&cookie), now);
            assert_eq!(after, "ana@example.com", "{password_hash:?}");
        }
    }
}
