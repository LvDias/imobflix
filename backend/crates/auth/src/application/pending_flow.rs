use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{HashPurpose, Secrets};
use crate::enterprise::entities::User;

#[derive(Debug, Clone, Copy)]
pub struct PendingFlow {
    pub cookie: &'static str,
    pub lifetime: Duration,
    password_proof: &'static str,
}

pub const SIGN_UP: PendingFlow = PendingFlow {
    cookie: "sign_up",
    lifetime: Duration::days(7),
    password_proof: "sign_up_password",
};

pub const SECOND_STEP: PendingFlow = PendingFlow {
    cookie: "second_step",
    lifetime: Duration::minutes(10),
    password_proof: "second_step_password",
};

impl PendingFlow {
    pub fn issue(&self, secrets: &dyn Secrets, user: &User, now: OffsetDateTime) -> String {
        let claim = format!(
            "{}.{}",
            user.id().simple(),
            (now + self.lifetime).unix_timestamp()
        );
        let signature = secrets.hash(HashPurpose::Flow(self.cookie), &claim);
        let token = format!("{claim}.{signature}");
        let proof = secrets.hash(HashPurpose::Flow(self.password_proof), &bound(&token, user));
        format!("{token}.{proof}")
    }

    pub fn read(
        &self,
        secrets: &dyn Secrets,
        value: &str,
        now: OffsetDateTime,
    ) -> Result<Uuid, UseCaseError> {
        value
            .rsplit_once('.')
            .and_then(|(token, _)| self.verified_user(secrets, token, now))
            .ok_or(UseCaseError::Unauthorized)
    }

    pub fn is_bound_to(&self, secrets: &dyn Secrets, value: &str, user: &User) -> bool {
        let purpose = HashPurpose::Flow(self.password_proof);
        value
            .rsplit_once('.')
            .is_some_and(|(token, proof)| secrets.verify(purpose, &bound(token, user), proof))
    }

    fn verified_user(
        &self,
        secrets: &dyn Secrets,
        token: &str,
        now: OffsetDateTime,
    ) -> Option<Uuid> {
        let (claim, signature) = token.rsplit_once('.')?;
        if !secrets.verify(HashPurpose::Flow(self.cookie), claim, signature) {
            return None;
        }
        let (user_id, expires_at) = claim.split_once('.')?;
        let expires_at: i64 = expires_at.parse().ok()?;
        (now.unix_timestamp() < expires_at).then_some(())?;
        Uuid::parse_str(user_id).ok()
    }
}

fn bound(token: &str, user: &User) -> String {
    format!("{token}:{}", user.password_hash())
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::test_support::{secrets, verified_user};

    #[test]
    fn a_token_identifies_its_user_until_it_expires() {
        let secrets = secrets();
        let user = verified_user("ana@example.com");
        let user_id = user.id();
        let now = clock::now();
        let token = SIGN_UP.issue(secrets.as_ref(), &user, now);

        let read = |at| SIGN_UP.read(secrets.as_ref(), &token, at);

        assert_eq!(read(now).unwrap(), user_id);
        assert_eq!(
            read(now + SIGN_UP.lifetime - Duration::SECOND).unwrap(),
            user_id
        );
        assert!(matches!(
            read(now + SIGN_UP.lifetime),
            Err(UseCaseError::Unauthorized)
        ));
    }

    #[test]
    fn altered_tokens_and_tokens_of_another_flow_are_refused() {
        let secrets = secrets();
        let now = clock::now();
        let user = verified_user("ana@example.com");
        let token = SIGN_UP.issue(secrets.as_ref(), &user, now);
        let other_flow = PendingFlow {
            cookie: "second_step",
            ..SIGN_UP
        };
        let other_user = token.replace(
            &user.id().simple().to_string(),
            &Uuid::now_v7().simple().to_string(),
        );

        for altered in [other_user.as_str(), &token[1..], "", "a.b.c", "a.b.c.d"] {
            assert!(SIGN_UP.read(secrets.as_ref(), altered, now).is_err());
        }
        assert!(other_flow.read(secrets.as_ref(), &token, now).is_err());
        assert!(SIGN_UP.is_bound_to(secrets.as_ref(), &token, &user));
        assert!(!SECOND_STEP.is_bound_to(secrets.as_ref(), &token, &user));
        let cut = &token[..token.len() - 1];
        assert!(!SIGN_UP.is_bound_to(secrets.as_ref(), cut, &user));
    }
}
