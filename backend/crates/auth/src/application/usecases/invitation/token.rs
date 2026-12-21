use std::fmt;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::{HashPurpose, Secrets};

const PURPOSE: HashPurpose<'static> = HashPurpose::Token("invitation");

#[derive(Clone)]
pub struct InvitationToken(String);

impl InvitationToken {
    pub fn generate(secrets: &dyn Secrets, invitation_id: Uuid) -> Result<Self, UseCaseError> {
        let secret = secrets.generate_token()?;
        Ok(Self(format!("{}.{secret}", invitation_id.simple())))
    }

    pub fn received(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn invitation_id(&self) -> Option<Uuid> {
        let (id, _) = self.0.split_once('.')?;
        Uuid::parse_str(id).ok()
    }

    pub fn hash(&self, secrets: &dyn Secrets) -> String {
        secrets.hash(PURPOSE, &self.0)
    }

    pub fn matches(&self, secrets: &dyn Secrets, stored_hash: &str) -> bool {
        secrets.verify(PURPOSE, &self.0, stored_hash)
    }
}

impl fmt::Debug for InvitationToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("InvitationToken(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::secrets;

    #[test]
    fn a_token_is_bound_to_its_invitation() {
        let secrets = secrets();
        let (id, other) = (Uuid::now_v7(), Uuid::now_v7());
        let token = InvitationToken::generate(secrets.as_ref(), id).unwrap();
        let hash = token.hash(secrets.as_ref());
        let moved = token
            .as_str()
            .replace(&id.simple().to_string(), &other.simple().to_string());

        assert_eq!(token.invitation_id(), Some(id));
        assert!(token.matches(secrets.as_ref(), &hash));
        assert!(!hash.contains(token.as_str()));
        assert!(!InvitationToken::received(moved).matches(secrets.as_ref(), &hash));
        assert_eq!(format!("{token:?}"), "InvitationToken(..)");
        for value in ["", "abc", "abc.def"] {
            assert!(
                InvitationToken::received(value.into())
                    .invitation_id()
                    .is_none()
            );
        }
    }
}
