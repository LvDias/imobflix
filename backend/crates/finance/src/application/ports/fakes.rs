use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ChargeMailer, ChargeNoticeEmail, DealDirectory, DealName, FinanceMember, FinanceMembers,
    RentalFeeDirectory,
};
use crate::enterprise::entities::EarnedFee;

#[derive(Default)]
pub struct InMemoryChargeMailer {
    sent: Mutex<Vec<ChargeNoticeEmail>>,
    refused: Mutex<Vec<Uuid>>,
}

impl InMemoryChargeMailer {
    pub fn sent(&self) -> Vec<ChargeNoticeEmail> {
        self.sent.lock().unwrap().clone()
    }

    pub fn refuse(&self, user_ids: Vec<Uuid>) {
        *self.refused.lock().unwrap() = user_ids;
    }
}

#[async_trait]
impl ChargeMailer for InMemoryChargeMailer {
    async fn send(&self, email: &ChargeNoticeEmail) -> Result<(), UseCaseError> {
        if self.refused.lock().unwrap().contains(&email.user_id) {
            return Err(UseCaseError::ExternalService("email_refused".into()));
        }
        self.sent.lock().unwrap().push(email.clone());
        Ok(())
    }
}

#[derive(Default)]
pub struct InMemoryFinanceMembers {
    by_workspace: Mutex<HashMap<Uuid, Vec<FinanceMember>>>,
}

impl InMemoryFinanceMembers {
    pub fn set(&self, workspace_id: Uuid, members: Vec<FinanceMember>) {
        self.by_workspace
            .lock()
            .unwrap()
            .insert(workspace_id, members);
    }
}

#[async_trait]
impl FinanceMembers for InMemoryFinanceMembers {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<FinanceMember>, UseCaseError> {
        Ok(self
            .by_workspace
            .lock()
            .unwrap()
            .get(&workspace_id)
            .cloned()
            .unwrap_or_default())
    }
}

#[derive(Default)]
pub struct InMemoryDealDirectory {
    names: Mutex<Vec<DealName>>,
    fails: Mutex<bool>,
}

impl InMemoryDealDirectory {
    pub fn insert(&self, name: DealName) {
        self.names.lock().unwrap().push(name);
    }

    pub fn fail(&self) {
        *self.fails.lock().unwrap() = true;
    }
}

#[async_trait]
impl DealDirectory for InMemoryDealDirectory {
    async fn names(&self, actor: &Actor, deal_ids: &[Uuid]) -> Result<Vec<DealName>, UseCaseError> {
        if *self.fails.lock().unwrap() {
            return Err(UseCaseError::Internal("deals are away".into()));
        }
        let sees_buyer = actor.require("customer:read").is_ok();
        let names = self.names.lock().unwrap();
        Ok(names
            .iter()
            .filter(|name| deal_ids.contains(&name.deal_id))
            .map(|name| DealName {
                buyer_name: name.buyer_name.clone().filter(|_| sees_buyer),
                can_open: sees_buyer,
                ..name.clone()
            })
            .collect())
    }
}

/// By account, as the rentals are.
#[derive(Default)]
pub struct InMemoryRentalFees {
    fees: Mutex<Vec<(Uuid, EarnedFee)>>,
}

impl InMemoryRentalFees {
    pub fn set(&self, workspace_id: Uuid, fee: EarnedFee) {
        let mut fees = self.fees.lock().unwrap();
        fees.retain(|(_, known)| known.record_id != fee.record_id);
        fees.push((workspace_id, fee));
    }
}

#[async_trait]
impl RentalFeeDirectory for InMemoryRentalFees {
    async fn earned(
        &self,
        workspace_id: Uuid,
        record_ids: &[Uuid],
    ) -> Result<Vec<EarnedFee>, UseCaseError> {
        let fees = self.fees.lock().unwrap();
        let asked = |(owner, fee): &&(Uuid, EarnedFee)| {
            *owner == workspace_id && record_ids.contains(&fee.record_id)
        };
        Ok(fees
            .iter()
            .filter(asked)
            .map(|(_, fee)| fee.clone())
            .collect())
    }
}
