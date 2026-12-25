use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::value_objects::{Email, Role};

pub const INVITATION_LIFETIME: Duration = Duration::days(7);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationData {
    pub workspace_id: Uuid,
    pub email: Email,
    /// None: only opens the sign-up, for an account of the person's own. Nobody joins with it.
    pub role: Option<Role>,
    pub token_hash: String,
    pub invited_by: Uuid,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    id: Uuid,
    data: InvitationData,
}

impl Invitation {
    pub fn restore(id: Uuid, data: InvitationData) -> Self {
        Self { id, data }
    }

    pub fn renewed(&self, token_hash: String, now: OffsetDateTime) -> Self {
        let mut renewed = self.clone();
        renewed.data.token_hash = token_hash;
        renewed.data.expires_at = now + INVITATION_LIFETIME;
        renewed
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.data.workspace_id
    }

    pub fn email(&self) -> &Email {
        &self.data.email
    }

    pub fn role(&self) -> Option<Role> {
        self.data.role
    }

    pub fn token_hash(&self) -> &str {
        &self.data.token_hash
    }

    pub fn invited_by(&self) -> Uuid {
        self.data.invited_by
    }

    pub fn created_at(&self) -> OffsetDateTime {
        self.data.created_at
    }

    pub fn expires_at(&self) -> OffsetDateTime {
        self.data.expires_at
    }

    pub fn is_expired(&self, now: OffsetDateTime) -> bool {
        self.data.expires_at <= now
    }
}
