use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    Arrival, ContactConsent, SiteLead, SiteLeadRepository,
};

#[derive(Default)]
pub struct InMemorySiteLeadRepository {
    same_whatsapp: Vec<Uuid>,
    open_deal: Option<Uuid>,
    submissions: Mutex<Vec<(Uuid, Uuid)>>,
    arrivals: Mutex<Vec<Arrival>>,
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
        workspace_id: Uuid,
        deal_id: Uuid,
        _event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.dismissed.lock().unwrap().push((workspace_id, deal_id));
        Ok(())
    }

    async fn list_consents(
        &self,
        _workspace_id: Uuid,
        _contact_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<ContactConsent>, u64), UseCaseError> {
        Ok((Vec::new(), 0))
    }
}
