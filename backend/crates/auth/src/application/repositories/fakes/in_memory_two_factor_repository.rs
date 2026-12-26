use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::TwoFactorRepository;
use crate::enterprise::entities::{Notice, PersonEvent, RecoveryCode, SecondFactor, TwoFactor};

#[derive(Default)]
struct Stored {
    rows: Vec<(TwoFactor, Option<i64>)>,
    events: Vec<PersonEvent>,
    notices: Vec<Notice>,
    used: Vec<(Uuid, String, RecoveryCode)>,
}

impl Stored {
    fn consume(
        &mut self,
        two_factor_id: Uuid,
        factor: SecondFactor,
        ticket_hash: Option<&str>,
    ) -> Option<u64> {
        let (row, last_step) = self
            .rows
            .iter_mut()
            .find(|(row, _)| row.id() == two_factor_id && row.is_enabled())?;
        let mut codes = row.unused_recovery_codes().to_vec();
        match factor {
            SecondFactor::Totp { step } => {
                last_step.is_none_or(|last| last < step).then_some(())?;
                *last_step = Some(step);
            }
            SecondFactor::RecoveryCode { id } => {
                let position = codes.iter().position(|code| code.id == id)?;
                let code = codes.remove(position);
                if let Some(hash) = ticket_hash {
                    self.used.push((two_factor_id, hash.to_string(), code));
                }
            }
        }
        let left = codes.len() as u64;
        *row = with_codes(row, codes);
        Some(left)
    }
}

fn with_codes(row: &TwoFactor, codes: Vec<RecoveryCode>) -> TwoFactor {
    TwoFactor::restore(
        row.id(),
        row.user_id(),
        row.encrypted_secret().to_vec(),
        true,
        codes,
    )
}

#[derive(Default)]
pub struct InMemoryTwoFactorRepository {
    stored: Mutex<Stored>,
}

impl InMemoryTwoFactorRepository {
    pub fn events(&self) -> Vec<PersonEvent> {
        self.stored.lock().unwrap().events.clone()
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.stored.lock().unwrap().notices.clone()
    }
}

#[async_trait]
impl TwoFactorRepository for InMemoryTwoFactorRepository {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<TwoFactor>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        let row = stored.rows.iter().find(|(row, _)| row.user_id() == user_id);
        Ok(row.map(|(row, _)| row.clone()))
    }

    async fn start_setup(
        &self,
        two_factor: &TwoFactor,
        _now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let rows = &mut self.stored.lock().unwrap().rows;
        rows.retain(|(row, _)| row.user_id() != two_factor.user_id() || row.is_enabled());
        let free = rows
            .iter()
            .all(|(row, _)| row.user_id() != two_factor.user_id());
        if free {
            rows.push((two_factor.clone(), None));
        }
        Ok(free)
    }

    async fn enable(
        &self,
        id: Uuid,
        used_step: i64,
        recovery_codes: &[RecoveryCode],
        _now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let pending = stored
            .rows
            .iter_mut()
            .find(|(row, _)| row.id() == id && !row.is_enabled());
        let Some((row, last_step)) = pending else {
            return Ok(false);
        };
        *row = with_codes(row, recovery_codes.to_vec());
        *last_step = Some(used_step);
        stored.events.push(event.clone());
        stored.notices.push(notice.clone());
        Ok(true)
    }

    async fn find_used_by_ticket(
        &self,
        id: Uuid,
        ticket_hash: &str,
    ) -> Result<Vec<RecoveryCode>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        let used = stored
            .used
            .iter()
            .filter(|(two_factor_id, hash, _)| *two_factor_id == id && hash == ticket_hash);
        Ok(used.map(|(_, _, code)| code.clone()).collect())
    }

    async fn consume(
        &self,
        id: Uuid,
        factor: SecondFactor,
        ticket_hash: &str,
        _now: OffsetDateTime,
        event: Option<&PersonEvent>,
    ) -> Result<Option<u64>, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let left = stored.consume(id, factor, Some(ticket_hash));
        if left.is_some() {
            stored.events.extend(event.cloned());
        }
        Ok(left)
    }

    async fn disable(
        &self,
        id: Uuid,
        factor: SecondFactor,
        _now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if stored.consume(id, factor, None).is_none() {
            return Ok(false);
        }
        stored.rows.retain(|(row, _)| row.id() != id);
        stored.events.push(event.clone());
        stored.notices.push(notice.clone());
        Ok(true)
    }
}
