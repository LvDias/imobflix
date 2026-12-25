use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};

use crate::application::ports::{AccountPeople, MemberDirectory};
use crate::application::repositories::traits::{
    ErasureRequestFilter, ErasureRequestRepository, ListedErasure,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ErasureStatus, is_question_late};

pub struct ErasureView {
    pub listed: ListedErasure,
    pub can_contest: bool,
    pub can_attach: bool,
    pub attaching_takes_the_password: bool,
    pub can_cancel: bool,
    pub can_open_document: bool,
    pub can_answer_closing: bool,
    pub waits_for_answer: bool,
    pub is_late: bool,
    pub nobody_can_answer: bool,
}

pub struct ListErasuresResponse {
    pub data: Vec<ErasureView>,
    pub meta: PageMeta,
}

pub struct ListErasuresUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub members: Arc<dyn MemberDirectory>,
}

impl ListErasuresUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        filter: ErasureRequestFilter,
        page: PageRequest,
    ) -> Result<ListErasuresResponse, UseCaseError> {
        actor.require("customer:read")?;
        let scope = Scope::from(actor);
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let writes = actor.require("customer:write").is_ok();
        let manages = actor.require("customer:manage").is_ok();
        let now = clock::now();
        let (listed, total) = self.requests.list(scope, filter, page, now).await?;
        let people: AccountPeople = self.members.list(actor.workspace_id()).await?.into();
        let data = listed
            .into_iter()
            .map(|mut listed| {
                let is_open = listed.status == ErasureStatus::Open;
                let changes = is_open && !listed.is_only_agency_copy;
                let is_broker = who.id == listed.broker_member_id;
                let is_manager = manages && !is_broker;
                // The broker only learns that the account has something to decide.
                let since = listed.question_since.filter(|_| is_open);
                let items_since = listed.items_since.filter(|_| is_open);
                listed.items_since = items_since.filter(|_| is_manager);
                // The property may be one that they do not see, and a reason given only sometimes would tell it.
                if !manages {
                    listed.kept_by = None;
                    listed.waits_for_property_copy = false;
                }
                if !is_manager {
                    listed.closings.clear();
                    listed.question_since = None;
                    let kept_anyway = listed.kept_anyway_until.take();
                    // It would only explain the date that they do not get.
                    if listed.retained_until.is_none() && kept_anyway.is_some() {
                        listed.kept_by = None;
                    }
                    listed.refused_at = None;
                    listed.refused_by = None;
                }
                let is_waiting = listed.closings.iter().any(|closing| !closing.is_confirmed);
                let reads_it = manages || who.id == listed.requested_by;
                ErasureView {
                    can_answer_closing: is_manager && is_open && is_waiting,
                    waits_for_answer: since.is_some(),
                    is_late: is_manager
                        && [since, items_since]
                            .into_iter()
                            .flatten()
                            .any(|since| is_question_late(since, now)),
                    nobody_can_answer: (reads_it && since.is_some()
                        || manages && items_since.is_some())
                        && !people.can_answer(listed.broker_member_id),
                    can_contest: writes && is_broker && changes && listed.terms.can_contest(now),
                    can_attach: is_manager && changes && listed.terms.can_attach(now),
                    attaching_takes_the_password: listed.terms.attaching_takes_the_password(now),
                    can_cancel: is_manager && changes,
                    can_open_document: is_manager && listed.terms.is_attached,
                    listed,
                }
            })
            .collect();

        Ok(ListErasuresResponse {
            data,
            meta: page.meta(total),
        })
    }
}
