use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct RecoveryCode {
    pub id: Uuid,
    pub hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondFactor {
    Totp { step: i64 },
    RecoveryCode { id: Uuid },
}

#[derive(Clone, PartialEq, Eq)]
pub struct TwoFactor {
    id: Uuid,
    user_id: Uuid,
    encrypted_secret: Vec<u8>,
    enabled: bool,
    unused_recovery_codes: Vec<RecoveryCode>,
}

impl TwoFactor {
    pub fn new(id: Uuid, user_id: Uuid, encrypted_secret: Vec<u8>) -> Self {
        Self::restore(id, user_id, encrypted_secret, false, Vec::new())
    }

    pub fn restore(
        id: Uuid,
        user_id: Uuid,
        encrypted_secret: Vec<u8>,
        enabled: bool,
        unused_recovery_codes: Vec<RecoveryCode>,
    ) -> Self {
        Self {
            id,
            user_id,
            encrypted_secret,
            enabled,
            unused_recovery_codes,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn encrypted_secret(&self) -> &[u8] {
        &self.encrypted_secret
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn unused_recovery_codes(&self) -> &[RecoveryCode] {
        &self.unused_recovery_codes
    }
}
