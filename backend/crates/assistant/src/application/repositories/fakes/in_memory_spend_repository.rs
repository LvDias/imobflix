use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::SpendRepository;
use crate::enterprise::entities::{Ceilings, ModelCall, Reached, Spent, Usage};

#[derive(Default)]
pub struct InMemorySpendRepository {
    pub calls: Mutex<Vec<(ModelCall, Option<i64>)>>,
    pub fails_to_settle: Mutex<bool>,
    pub logins_kept_from: Mutex<Option<Date>>,
    pub warnings: Mutex<Vec<Date>>,
}

impl InMemorySpendRepository {
    pub fn charged(&self) -> Vec<Option<i64>> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|(_, charged)| *charged).collect()
    }
}

#[async_trait]
impl SpendRepository for InMemorySpendRepository {
    async fn reserve(
        &self,
        call: &ModelCall,
        ceilings: &Ceilings,
    ) -> Result<Option<Reached>, UseCaseError> {
        let mut calls = self.calls.lock().unwrap();
        let today = clock::business_date(call.started_at);
        let mut spent = Spent::default();
        let mut questions = BTreeSet::new();
        for (other, charged) in calls.iter() {
            let day = clock::business_date(other.started_at);
            if (day.year(), day.month()) != (today.year(), today.month()) {
                continue;
            }
            let cost = charged.unwrap_or(other.reserved);
            spent.everyone += cost;
            if other.workspace_id == call.workspace_id {
                spent.account += cost;
            }
            if other.user_id == call.user_id {
                spent.person += cost;
                if day == today && other.answer_id != call.answer_id {
                    questions.insert(other.answer_id);
                }
            }
        }
        spent.questions_today = questions.len() as i64;
        let reached = ceilings.reached(&spent, call.reserved);
        if reached.is_none() {
            calls.push((call.clone(), None));
        }
        Ok(reached)
    }

    async fn settle(
        &self,
        call: &ModelCall,
        charged: i64,
        _: Option<Usage>,
        _: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if *self.fails_to_settle.lock().unwrap() {
            return Err(UseCaseError::Internal("the database is down".into()));
        }
        let mut calls = self.calls.lock().unwrap();
        let mut calls = calls.iter_mut();
        if let Some((_, settled)) = calls.find(|(other, _)| other.id == call.id) {
            settled.get_or_insert(charged);
        }
        Ok(())
    }

    async fn charged_for(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        answer_id: Uuid,
        since: Date,
    ) -> Result<Vec<Option<i64>>, UseCaseError> {
        let calls = self.calls.lock().unwrap();
        let calls = calls.iter().filter(|(call, _)| {
            (call.workspace_id, call.user_id, call.answer_id) == (workspace_id, user_id, answer_id)
                && clock::business_date(call.started_at) >= since
        });
        Ok(calls.map(|(_, charged)| *charged).collect())
    }

    async fn account_spend(&self, workspace_id: Uuid, day: Date) -> Result<i64, UseCaseError> {
        let calls = self.calls.lock().unwrap();
        let calls = calls.iter().filter(|(call, _)| {
            let spent_on = clock::business_date(call.started_at);
            call.workspace_id == workspace_id
                && (spent_on.year(), spent_on.month()) == (day.year(), day.month())
        });
        Ok(calls
            .map(|(call, charged)| charged.unwrap_or(call.reserved))
            .sum())
    }

    async fn total_spend(&self, day: Date) -> Result<i64, UseCaseError> {
        let calls = self.calls.lock().unwrap();
        let calls = calls.iter().filter(|(call, _)| {
            let spent_on = clock::business_date(call.started_at);
            (spent_on.year(), spent_on.month()) == (day.year(), day.month())
        });
        Ok(calls
            .map(|(call, charged)| charged.unwrap_or(call.reserved))
            .sum())
    }

    async fn is_warned(&self, month: Date) -> Result<bool, UseCaseError> {
        Ok(self.warnings.lock().unwrap().contains(&month))
    }

    async fn store_warning(&self, month: Date, _: OffsetDateTime) -> Result<(), UseCaseError> {
        self.warnings.lock().unwrap().push(month);
        Ok(())
    }

    async fn forget_logins(&self, first_kept: Date) -> Result<(), UseCaseError> {
        *self.logins_kept_from.lock().unwrap() = Some(first_kept);
        Ok(())
    }
}
