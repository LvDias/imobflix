use shared_kernel::UseCaseError;

use crate::enterprise::entities::User;
use crate::enterprise::value_objects::{Email, Phone};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContactChannel {
    Email,
    Phone,
}

impl ContactChannel {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        match value {
            "email" => Ok(Self::Email),
            "phone" => Ok(Self::Phone),
            _ => Err(UseCaseError::NotFound("contact_channel")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::Phone => "phone",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContactAddress {
    Email(Email),
    Phone(Phone),
}

impl ContactAddress {
    pub fn of(user: &User, channel: ContactChannel) -> Self {
        match channel {
            ContactChannel::Email => Self::Email(user.email().clone()),
            ContactChannel::Phone => Self::Phone(user.phone().clone()),
        }
    }

    pub fn channel(&self) -> ContactChannel {
        match self {
            Self::Email(_) => ContactChannel::Email,
            Self::Phone(_) => ContactChannel::Phone,
        }
    }

    pub fn unique_value(&self) -> &str {
        match self {
            Self::Email(email) => email.normalized(),
            Self::Phone(phone) => phone.as_e164(),
        }
    }

    pub fn as_typed(&self) -> &str {
        match self {
            Self::Email(email) => email.address(),
            Self::Phone(phone) => phone.as_e164(),
        }
    }
}
