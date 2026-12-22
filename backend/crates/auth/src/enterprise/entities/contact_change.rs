use shared_kernel::SignedInUser;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::value_objects::ContactAddress;

#[derive(Clone)]
pub struct ContactChange {
    user_id: Uuid,
    session_id: Uuid,
    address: ContactAddress,
    created_at: OffsetDateTime,
}

impl ContactChange {
    pub const LIFETIME: Duration = Duration::minutes(30);

    pub fn new(signed_in: &SignedInUser, address: ContactAddress, now: OffsetDateTime) -> Self {
        Self::restore(signed_in.user_id, signed_in.session_id, address, now)
    }

    pub fn restore(
        user_id: Uuid,
        session_id: Uuid,
        address: ContactAddress,
        created_at: OffsetDateTime,
    ) -> Self {
        Self {
            user_id,
            session_id,
            address,
            created_at,
        }
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn session_id(&self) -> Uuid {
        self.session_id
    }

    pub fn address(&self) -> &ContactAddress {
        &self.address
    }

    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }

    pub fn is_open_for(&self, signed_in: &SignedInUser, now: OffsetDateTime) -> bool {
        self.user_id == signed_in.user_id
            && self.session_id == signed_in.session_id
            && now < self.created_at + Self::LIFETIME
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::enterprise::value_objects::Phone;

    #[test]
    fn a_change_is_open_only_for_30_minutes_and_in_the_session_that_gave_the_password() {
        let now = clock::now();
        let signed_in = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let other_session = SignedInUser {
            session_id: Uuid::now_v7(),
            ..signed_in
        };
        let phone = ContactAddress::Phone(Phone::parse("62900000001").unwrap());
        let change = ContactChange::new(&signed_in, phone, now);

        assert!(change.is_open_for(&signed_in, now + Duration::minutes(29)));
        assert!(!change.is_open_for(&signed_in, now + Duration::minutes(30)));
        assert!(!change.is_open_for(&other_session, now));
    }
}
