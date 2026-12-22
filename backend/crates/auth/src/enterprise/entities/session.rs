use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::value_objects::Device;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    id: Uuid,
    user_id: Uuid,
    device: Device,
    last_used_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshTokenState {
    Current,
    JustReplaced,
    Reused,
}

impl Session {
    pub const IDLE_LIFETIME: Duration = Duration::days(30);
    pub const ABSOLUTE_LIFETIME: Duration = Duration::days(90);
    pub const CONCURRENT_REFRESH_WINDOW: Duration = Duration::seconds(10);

    pub fn new(user_id: Uuid, device: Device, now: OffsetDateTime) -> Self {
        Self::restore(Uuid::now_v7(), user_id, device, now)
    }

    pub fn restore(id: Uuid, user_id: Uuid, device: Device, last_used_at: OffsetDateTime) -> Self {
        Self {
            id,
            user_id,
            device,
            last_used_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    pub fn last_used_at(&self) -> OffsetDateTime {
        self.last_used_at
    }

    pub fn idle_cutoff(now: OffsetDateTime) -> OffsetDateTime {
        now - Self::IDLE_LIFETIME
    }

    pub fn start_cutoff(now: OffsetDateTime) -> OffsetDateTime {
        now - Self::ABSOLUTE_LIFETIME
    }

    pub fn refresh_token_state(
        replaced_at: Option<OffsetDateTime>,
        now: OffsetDateTime,
    ) -> RefreshTokenState {
        match replaced_at {
            None => RefreshTokenState::Current,
            Some(at) if now < at + Self::CONCURRENT_REFRESH_WINDOW => {
                RefreshTokenState::JustReplaced
            }
            Some(_) => RefreshTokenState::Reused,
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_replaced_token_is_tolerated_only_for_ten_seconds() {
        let replaced = datetime!(2026-12-21 12:00 UTC);
        let state = |now| Session::refresh_token_state(Some(replaced), now);

        assert_eq!(
            Session::refresh_token_state(None, replaced),
            RefreshTokenState::Current
        );
        assert_eq!(
            state(replaced - Duration::MILLISECOND),
            RefreshTokenState::JustReplaced
        );
        assert_eq!(
            state(replaced + Duration::milliseconds(9_999)),
            RefreshTokenState::JustReplaced
        );
        assert_eq!(
            state(replaced + Duration::seconds(10)),
            RefreshTokenState::Reused
        );
    }
}
