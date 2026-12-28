use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Actor, Channel, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ};
use crate::application::ports::OwnerDirectory;
use crate::application::repositories::traits::{HistoryLine, ReferralReason};
use crate::application::usecases::owner::READ_CUSTOMERS;

pub struct ListPropertyHistoryRequest {
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListPropertyHistoryResponse {
    pub data: Vec<(HistoryLine, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListPropertyHistoryUseCase {
    desk: PropertyDesk,
    owner_directory: Arc<dyn OwnerDirectory>,
}

impl ListPropertyHistoryUseCase {
    pub fn new(desk: PropertyDesk, owner_directory: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            desk,
            owner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertyHistoryRequest,
    ) -> Result<ListPropertyHistoryResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.id).await?;
        let workspace_id = actor.workspace_id();
        let (lines, total) = self
            .desk
            .property_repository
            .list_history(workspace_id, request.id, request.page)
            .await?;
        let names = self.desk.names(workspace_id).await?;
        let referrers = self.seen_referrers(actor, &lines).await?;
        let named = |mut line: HistoryLine| {
            line.reason = line.reason.filter(|reason| match &referrers {
                Some(seen) => reason.referrer_ids.iter().all(|id| seen.contains(id)),
                None => false,
            });
            let author = line.changed_by_member_id;
            let name = author.and_then(|id| names.get(&id).cloned());
            (line, name)
        };
        Ok(ListPropertyHistoryResponse {
            data: lines.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }

    /// Who the reasons are about and the actor sees. `None` for who reads no reason, the chat included.
    async fn seen_referrers(
        &self,
        actor: &Actor,
        lines: &[HistoryLine],
    ) -> Result<Option<HashSet<Uuid>>, UseCaseError> {
        if actor.require(READ_CUSTOMERS).is_err() || actor.channel() != Channel::Web {
            return Ok(None);
        }
        let reasons = lines.iter().filter_map(|line| line.reason.as_ref());
        let ids = reasons.flat_map(|ReferralReason { referrer_ids, .. }| referrer_ids);
        let ids: Vec<Uuid> = ids.copied().collect();
        if ids.is_empty() {
            return Ok(Some(HashSet::new()));
        }
        let seen = self.owner_directory.list(actor, &ids).await?;
        Ok(Some(seen.into_iter().map(|contact| contact.id).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn who_left_the_account_has_no_name_and_another_account_finds_nothing() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let request = || ListPropertyHistoryRequest {
            id,
            page: PageRequest::default(),
        };
        let use_case = ListPropertyHistoryUseCase::new(scene.desk(), scene.owners.clone());
        let named = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!(named.data[0].1.as_deref(), Some("Titular"));
        scene.leaves(&scene.owner).await;
        let unnamed = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!((unnamed.data[0].1.clone(), unnamed.meta.total), (None, 1));
        for (actor, expected) in [(&scene.stranger, 404), (&scene.finance, 403)] {
            assert_eq!(status(use_case.handle(actor, request()).await), expected);
        }
    }
}
