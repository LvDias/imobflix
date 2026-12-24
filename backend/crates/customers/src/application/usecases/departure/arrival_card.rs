use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::arrival_marked;
use crate::application::repositories::traits::{ArrivalCard, ArrivalCardRepository, ArrivalStep};

pub struct GetArrivalUseCase {
    pub arrivals: Arc<dyn ArrivalCardRepository>,
}

pub struct GetArrivalResponse {
    pub card: ArrivalCard,
    pub may_be_repeated: bool,
    pub missing_files_count: usize,
}

impl GetArrivalUseCase {
    /// Who does not read documents only learns that the customer may be repeated and how many files
    /// are missing: the name of a file may say what is in it.
    pub async fn handle(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<GetArrivalResponse>, UseCaseError> {
        actor.require("customer:read")?;
        let Some(mut card) = self.arrivals.find(actor.into(), id).await? else {
            return Ok(None);
        };
        let mut may_be_repeated = card.has_same_contact;
        let missing_files_count = card.missing_files.len();
        if actor.require("customer:document").is_err() {
            may_be_repeated |= card.same_document.take().is_some();
            card.missing_files.clear();
        }
        Ok(Some(GetArrivalResponse {
            card,
            may_be_repeated,
            missing_files_count,
        }))
    }
}

/// "Já avisei" and "Já conferi". The Imobflix tells the customer nothing by itself.
pub struct MarkArrivalUseCase {
    pub arrivals: Arc<dyn ArrivalCardRepository>,
}

impl MarkArrivalUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        id: Uuid,
        step: ArrivalStep,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;
        let audit = arrival_marked(actor, id, step)?;
        self.arrivals.mark(actor.into(), id, step, audit).await
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use shared_kernel::{OutboxEvent, clock};

    use super::*;
    use crate::application::scope::Scope;
    use crate::test_support::actor;

    struct Arrived(Uuid);

    #[async_trait]
    impl ArrivalCardRepository for Arrived {
        async fn find(&self, _: Scope, _: Uuid) -> Result<Option<ArrivalCard>, UseCaseError> {
            Ok(Some(ArrivalCard {
                arrived_at: clock::now(),
                told_at: None,
                reviewed_at: None,
                changes: Vec::new(),
                same_document: Some((self.0, "Ana Inventada".into())),
                has_same_contact: false,
                missing_files: vec!["rg-inventado.pdf".into()],
                documents_waited_until: None,
                files_may_name_others: false,
            }))
        }

        async fn mark(
            &self,
            _: Scope,
            _: Uuid,
            _: ArrivalStep,
            audit: OutboxEvent,
        ) -> Result<(), UseCaseError> {
            assert_eq!(audit.payload["changes"]["arrival_told"], true);
            Ok(())
        }
    }

    #[tokio::test]
    async fn only_who_reads_documents_learns_who_has_the_same_one_and_which_files_are_missing() {
        let same = Uuid::now_v7();
        let get = GetArrivalUseCase {
            arrivals: Arc::new(Arrived(same)),
        };
        let read = async |permissions: &[&str]| {
            let who = actor(Uuid::now_v7(), permissions);
            get.handle(&who, Uuid::now_v7()).await
        };
        let shown = read(&["customer:read", "customer:document"]).await;
        let shown = shown.unwrap().unwrap();
        assert_eq!(shown.card.same_document.unwrap().0, same);
        assert!(!shown.may_be_repeated);
        assert_eq!(shown.card.missing_files, ["rg-inventado.pdf"]);
        assert_eq!(shown.missing_files_count, 1);
        let hidden = read(&["customer:read"]).await.unwrap().unwrap();
        assert_eq!(hidden.card.same_document, None);
        assert!(hidden.may_be_repeated);
        assert!(hidden.card.missing_files.is_empty());
        assert_eq!(hidden.missing_files_count, 1);
        assert_eq!(read(&[]).await.err().unwrap().status(), 403);
    }

    #[tokio::test]
    async fn only_who_writes_marks_it() {
        let mark = MarkArrivalUseCase {
            arrivals: Arc::new(Arrived(Uuid::now_v7())),
        };
        for (permission, is_allowed) in [("customer:write", true), ("customer:read", false)] {
            let who = actor(Uuid::now_v7(), &[permission]);
            let marked = mark.handle(&who, Uuid::now_v7(), ArrivalStep::Told).await;
            assert_eq!(marked.is_ok(), is_allowed);
        }
    }
}
