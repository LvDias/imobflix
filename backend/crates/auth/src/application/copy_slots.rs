use std::sync::{Arc, Mutex, PoisonError};

use shared_kernel::UseCaseError;
use time::Duration;
use uuid::Uuid;

pub const OPEN_COPIES: usize = 8;
pub const OPEN_COPIES_PER_PERSON: usize = 1;
pub const OPEN_COPIES_PER_IP: usize = 2;
const RETRY_WHEN_BUSY: Duration = Duration::minutes(1);

#[derive(Clone, PartialEq, Eq)]
struct Holder {
    user_id: Uuid,
    ip_subject: String,
}

/// Who has a copy of the own data being made or sent.
#[derive(Default)]
pub struct CopySlots(Mutex<Vec<Holder>>);

impl CopySlots {
    pub fn take(
        self: &Arc<Self>,
        user_id: Uuid,
        ip_subject: &str,
    ) -> Result<CopySlot, UseCaseError> {
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let of_the_person = open.iter().filter(|other| other.user_id == user_id);
        let of_the_ip = open.iter().filter(|other| other.ip_subject == ip_subject);
        if open.len() >= OPEN_COPIES
            || of_the_person.count() >= OPEN_COPIES_PER_PERSON
            || of_the_ip.count() >= OPEN_COPIES_PER_IP
        {
            return Err(UseCaseError::LimitReached {
                code: "data_copy_busy",
                message: "Há muitos downloads agora. Tente de novo em alguns minutos.".into(),
                retry_after: Some(RETRY_WHEN_BUSY),
            });
        }
        let holder = Holder {
            user_id,
            ip_subject: ip_subject.into(),
        };
        open.push(holder.clone());
        Ok(CopySlot {
            slots: self.clone(),
            holder,
        })
    }
}

/// Given back when dropped.
pub struct CopySlot {
    slots: Arc<CopySlots>,
    holder: Holder,
}

impl Drop for CopySlot {
    fn drop(&mut self) {
        let mut open = self.slots.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(position) = open.iter().position(|other| *other == self.holder) {
            open.swap_remove(position);
        }
    }
}
