use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{Email, Phone};

#[derive(Clone)]
pub struct UserData {
    pub name: String,
    pub email: Email,
    pub phone: Phone,
    pub password_hash: String,
    pub email_verified_at: Option<OffsetDateTime>,
    pub phone_verified_at: Option<OffsetDateTime>,
}

#[derive(Clone)]
pub struct User {
    id: Uuid,
    data: UserData,
}

impl User {
    pub fn restore(id: Uuid, data: UserData) -> Self {
        Self { id, data }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.data.name
    }

    pub fn email(&self) -> &Email {
        &self.data.email
    }

    pub fn phone(&self) -> &Phone {
        &self.data.phone
    }

    pub fn password_hash(&self) -> &str {
        &self.data.password_hash
    }

    pub fn is_email_verified(&self) -> bool {
        self.data.email_verified_at.is_some()
    }

    pub fn is_phone_verified(&self) -> bool {
        self.data.phone_verified_at.is_some()
    }
}
