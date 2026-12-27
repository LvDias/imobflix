use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    Arrival, ContactConsent, SiteLead, SiteLeadRepository,
};
use crate::application::scope::Scope;

#[derive(Default)]
pub struct InMemorySiteLeadRepository {
    same_whatsapp: Vec<Uuid>,
    open_deal: Option<Uuid>,
    submissions: Mutex<Vec<(Uuid, Uuid)>>,
    arrivals: Mutex<Vec<Arrival>>,
    /// How many times a property is refused, as one that changed.
    conflicts: Mutex<usize>,
    dismissed: Mutex<Vec<(Uuid, Uuid)>>,
}

impl InMemorySiteLeadRepository {
    pub fn knowing(same_whatsapp: Vec<Uuid>, open_deal: Option<Uuid>) -> Self {
        Self {
            same_whatsapp,
            open_deal,
            ..Self::default()
        }
    }

    pub fn conflicting(times: usize) -> Self {
        Self {
            conflicts: Mutex::new(times),
            ..Self::default()
        }
    }

    pub fn take_arrivals(&self) -> Vec<Arrival> {
        std::mem::take(&mut self.arrivals.lock().unwrap())
    }

    pub fn dismissed(&self) -> Vec<(Uuid, Uuid)> {
        self.dismissed.lock().unwrap().clone()
    }
}

#[async_trait]
impl SiteLeadRepository for InMemorySiteLeadRepository {
    async fn is_stored(
        &self,
        _workspace_id: Uuid,
        form_id: Uuid,
        submission_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let submissions = self.submissions.lock().unwrap();
        Ok(submissions.contains(&(form_id, submission_id)))
    }

    async fn receive(&self, lead: &SiteLead) -> Result<(), UseCaseError> {
        if lead.property.is_some() {
            let mut left = self.conflicts.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                return Err(UseCaseError::Conflict("property".into()));
            }
        }
        let arrival = lead.arrive(Uuid::now_v7(), &self.same_whatsapp, self.open_deal)?;
        self.submissions
            .lock()
            .unwrap()
            .push((lead.submission.form_id, lead.submission.id));
        self.arrivals.lock().unwrap().push(arrival);
        Ok(())
    }

    async fn dismiss_duplicate(
        &self,
        scope: Scope,
        deal_id: Uuid,
        _event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        self.dismissed.lock().unwrap().push((workspace_id, deal_id));
        Ok(())
    }

    async fn list_consents(
        &self,
        _scope: Scope,
        _contact_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<ContactConsent>, u64), UseCaseError> {
        Ok((Vec::new(), 0))
    }
}
