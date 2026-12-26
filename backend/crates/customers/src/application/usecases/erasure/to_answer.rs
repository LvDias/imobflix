use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{
    AskedOf, RequestToAnswer, RequestToAnswerRepository,
};
use crate::application::scope::Scope;

pub struct ListRequestsToAnswerResponse {
    /// With the name of the account that asks.
    pub data: Vec<(RequestToAnswer, Option<String>)>,
    pub meta: PageMeta,
}

/// Where silence erases, or a correction waits: every account of the person and every agency they left.
/// It is read before accepting the terms, so it has nothing else of an account.
pub struct ListRequestsToAnswerUseCase {
    pub requests: Arc<dyn RequestToAnswerRepository>,
    pub members: Arc<dyn MemberDirectory>,
}

impl ListRequestsToAnswerUseCase {
    pub async fn handle(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<ListRequestsToAnswerResponse, UseCaseError> {
        let today = clock::business_date(clock::now());
        let mut waiting = self.requests.of_who_left(user_id, today).await?;
        let mut accounts = HashMap::new();
        for account in self.members.live_accounts_of(user_id).await? {
            let scope = Scope::from(&account.actor);
            let writes = account.actor.require("customer:write").is_ok();
            if writes && scope.agency_member().is_some() {
                waiting.extend(self.requests.of_broker(scope, today).await?);
                accounts.insert(scope.workspace_id(), account.name);
            }
        }
        waiting.sort_by_key(|one| {
            let until = one.answer_until;
            (until.is_none(), until, one.recorded_at, one.id)
        });
        let total = waiting.len() as u64;
        let skipped = usize::try_from(page.offset()).unwrap_or(usize::MAX);
        let shown = waiting.into_iter().skip(skipped);
        let shown: Vec<_> = shown.take(page.per_page as usize).collect();
        let departed = shown.iter().filter_map(|one| match &one.asked {
            AskedOf::WhoLeft(left) => Some((one.workspace_id, left.member_id)),
            AskedOf::Broker { .. } => None,
        });
        let departed: Vec<_> = departed.collect();
        let agencies = self.members.accepted_names(&departed).await?;
        let data = shown.into_iter().map(|one| {
            let name = match &one.asked {
                AskedOf::WhoLeft(left) => agencies.get(&left.member_id),
                AskedOf::Broker { .. } => accounts.get(&one.workspace_id),
            };
            let name = name.cloned();
            (one, name)
        });
        Ok(ListRequestsToAnswerResponse {
            data: data.collect(),
            meta: page.meta(total),
        })
    }
}
