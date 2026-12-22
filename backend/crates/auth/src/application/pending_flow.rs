use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{HashPurpose, Secrets};

#[derive(Debug, Clone, Copy)]
pub struct PendingFlow {
    pub cookie: &'static str,
    pub lifetime: Duration,
}

pub const SIGN_UP: PendingFlow = PendingFlow {
    cookie: "sign_up",
    lifetime: Duration::days(7),
};

pub const SECOND_STEP: PendingFlow = PendingFlow {
    cookie: "second_step",
    lifetime: Duration::minutes(10),
};

impl PendingFlow {
    pub fn issue(&self, secrets: &dyn Secrets, user_id: Uuid, now: OffsetDateTime) -> String {
        let claim = format!(
            "{}.{}",
            user_id.simple(),
            (now + self.lifetime).unix_timestamp()
        );
        let signature = secrets.hash(HashPurpose::Flow(self.cookie), &claim);
        format!("{claim}.{signature}")
    }

    pub fn read(
        &self,
        secrets: &dyn Secrets,
        token: &str,
        now: OffsetDateTime,
    ) -> Result<Uuid, UseCaseError> {
        self.verified_user(secrets, token, now)
            .ok_or(UseCaseError::Unauthorized)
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

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::test_support::secrets;

    #[test]
    fn a_token_identifies_its_user_until_it_expires() {
        let secrets = secrets();
        let user_id = Uuid::now_v7();
        let now = clock::now();
        let token = SIGN_UP.issue(secrets.as_ref(), user_id, now);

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
        let user_id = Uuid::now_v7();
        let token = SIGN_UP.issue(secrets.as_ref(), user_id, now);
        let other_flow = PendingFlow {
            cookie: "second_step",
            ..SIGN_UP
        };
        let other_user = token.replace(
            &user_id.simple().to_string(),
            &Uuid::now_v7().simple().to_string(),
        );

        for altered in [other_user.as_str(), &token[..token.len() - 1], "", "a.b.c"] {
            assert!(SIGN_UP.read(secrets.as_ref(), altered, now).is_err());
        }
        assert!(other_flow.read(secrets.as_ref(), &token, now).is_err());
    }
}
