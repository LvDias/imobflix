use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::User;
use crate::enterprise::value_objects::Email;

#[derive(Clone)]
pub struct PasswordRecovery {
    user_id: Uuid,
    email: Email,
    token_hash: String,
    created_at: OffsetDateTime,
}

impl PasswordRecovery {
    pub const LIFETIME: Duration = Duration::minutes(30);

    pub fn new(user: &User, token_hash: String, now: OffsetDateTime) -> Self {
        Self {
            user_id: user.id(),
            email: user.email().clone(),
            token_hash,
            created_at: now,
        }
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn email(&self) -> &Email {
        &self.email
    }

    pub fn token_hash(&self) -> &str {
        &self.token_hash
    }

    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }

    pub fn expires_at(&self) -> OffsetDateTime {
        self.created_at + Self::LIFETIME
    }
}
