use std::sync::Arc;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{
    CommissionChange, CommissionRepository, DealReopening, EntryRepository,
};
use crate::enterprise::entities::{Commission, Entry, EntryData};
use crate::enterprise::value_objects::{CommissionStatus, EntryStatus};

pub struct ReopenCommissionUseCase {
    entry_repository: Arc<dyn EntryRepository>,
    commission_repository: Arc<dyn CommissionRepository>,
}

impl ReopenCommissionUseCase {
    pub fn new(
        entry_repository: Arc<dyn EntryRepository>,
        commission_repository: Arc<dyn CommissionRepository>,
    ) -> Self {
        Self {
            entry_repository,
            commission_repository,
        }
    }

    pub async fn handle(&self, request: DealReopening) -> Result<(), UseCaseError> {
        let commissions = &self.commission_repository;
        let workspace_id = request.workspace_id;
        if commissions.keep_early_reopening(&request).await? {
            return Ok(());
        }
        let Some(before) = commissions
            .find_by_closing(workspace_id, request.closing_id)
            .await?
        else {
            return Ok(());
        };
        let entries = commissions
            .entries_of(workspace_id, &[before.record().id])
            .await?;
        let Some(after) = before.reopened(&entries, request.reopened_at) else {
            return Ok(());
        };
        let batch = self.batch(&after, entries).await?;
        commissions
            .save(&CommissionChange {
                before: &before,
                after: &after,
                batch: &batch,
                action: None,
                event: None,
            })
            .await
    }

    async fn batch(
        &self,
        after: &Commission,
        entries: Vec<Entry>,
    ) -> Result<EntryBatch, UseCaseError> {
        let record = after.record();
        let mut batch = EntryBatch::from_event(record.workspace_id);
        let Some(book_id) = record.book_id.filter(|_| !entries.is_empty()) else {
            return Ok(batch);
        };
        let catalog = self
            .entry_repository
            .catalog(record.workspace_id, book_id)
            .await?;
        for entry in entries {
            let status = match record.status {
                CommissionStatus::Reopened => EntryStatus::Cancelled,
                _ => entry.data().status,
            };
            let data = EntryData {
                status,
                ..entry.data().clone()
            };
            let checked = entry.changed(&catalog, entry.version(), data)?;
            batch = batch.update(entry, checked);
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::commission::review::ReviewStep;
    use crate::application::usecases::commission::scene::{NOW, Scene, closed_deal};
    use crate::enterprise::value_objects::CommissionIssue;

    fn statuses(scene: &Scene) -> Vec<EntryStatus> {
        let entries = scene.entries.entries();
        entries.iter().map(|entry| entry.data().status).collect()
    }

    #[tokio::test]
    async fn before_the_closing_it_leaves_no_commission_and_a_new_closing_creates_one() {
        let scene = Scene::new();
        let deal = closed_deal(910_000);
        for _ in 0..2 {
            scene.reopen(&deal).await.unwrap();
        }
        scene.deliver(&deal).await;
        scene.reopen(&deal).await.unwrap();
        assert!(scene.commissions.commissions().is_empty());

        let mut again = deal.clone();
        again.closing_id = Uuid::now_v7();
        scene.close(&again).await;
        assert_eq!(scene.commissions.commissions().len(), 1);
    }

    #[tokio::test]
    async fn what_was_not_confirmed_is_closed_also_when_discarded() {
        let scene = Scene::new();
        for step in [None, Some(ReviewStep::Discard)] {
            let deal = closed_deal(910_000);
            let id = scene.close(&deal).await;
            if let Some(step) = step {
                scene.review(id, step).await.unwrap();
            }
            for _ in 0..2 {
                scene.reopen(&deal).await.unwrap();
            }
            let record = scene.commission(id).record().clone();
            assert_eq!(record.status, CommissionStatus::Reopened);
            assert_eq!(record.reopened_at, Some(NOW));
            for step in [
                ReviewStep::Restore,
                ReviewStep::Discard,
                ReviewStep::Resolve,
            ] {
                let refused = scene.review(id, step).await;
                assert!(matches!(refused, Err(UseCaseError::Refused(_))));
            }
            let refused = scene.confirm(id, 1).await;
            assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        }
    }

    #[tokio::test]
    async fn with_nothing_received_every_installment_is_cancelled_without_an_actor() {
        let scene = Scene::new();
        let deal = closed_deal(910_000);
        let id = scene.close(&deal).await;
        scene.confirm(id, 3).await.unwrap();
        let audited = scene.entries.events().len();
        for _ in 0..2 {
            scene.reopen(&deal).await.unwrap();
        }
        assert_eq!(
            scene.commission(id).record().status,
            CommissionStatus::Reopened
        );
        assert_eq!(statuses(&scene), [EntryStatus::Cancelled; 3]);
        assert_eq!(scene.entries.events().len(), audited);
        scene.close(&deal).await;
        assert_eq!(scene.commissions.commissions().len(), 1);
    }

    #[tokio::test]
    async fn received_or_paired_changes_nothing_and_opens_an_issue_to_resolve() {
        for (status, transfer_id, reason) in [
            (EntryStatus::Settled, None, CommissionIssue::Received),
            (
                EntryStatus::Pending,
                Some(Uuid::now_v7()),
                CommissionIssue::Transfer,
            ),
        ] {
            let scene = Scene::new();
            let deal = closed_deal(910_000);
            let id = scene.close(&deal).await;
            scene.confirm(id, 3).await.unwrap();
            scene.change_entry(1, status, transfer_id).await;
            let before = scene.entries.entries();

            scene.reopen(&deal).await.unwrap();
            let record = scene.commission(id).record().clone();
            assert_eq!(record.status, CommissionStatus::Issue);
            assert_eq!(record.issue, Some(reason));
            assert_eq!(scene.entries.entries(), before);

            let mut again = deal.clone();
            again.closing_id = Uuid::now_v7();
            let new = scene.close(&again).await;
            let listed = scene.list_to_review().await;
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].commission.record().id, new);
            assert!(listed[0].has_other_issue);

            scene.review(id, ReviewStep::Resolve).await.unwrap();
            scene.reopen(&deal).await.unwrap();
            let resolved = scene.commission(id).record().clone();
            assert_eq!(resolved.status, CommissionStatus::Resolved);
            assert_eq!(scene.entries.entries(), before);
            // The money is still in the book, or never was.
            let has_money = reason == CommissionIssue::Received;
            assert_eq!(scene.list_to_review().await[0].has_other_issue, has_money);
            scene.change_entry(1, EntryStatus::Cancelled, None).await;
            assert!(!scene.list_to_review().await[0].has_other_issue);
        }
    }

    #[tokio::test]
    async fn an_installment_removed_or_cancelled_by_the_person_does_not_hold_the_reopening() {
        let scene = Scene::new();
        let deal = closed_deal(910_000);
        let id = scene.close(&deal).await;
        scene.confirm(id, 3).await.unwrap();
        scene.change_entry(0, EntryStatus::Cancelled, None).await;
        let removed = scene.entries.entries().remove(2);
        let batch = EntryBatch::new(&scene.owner).remove(removed);
        scene.entries.save(&batch).await.unwrap();
        scene.reopen(&deal).await.unwrap();
        assert_eq!(
            scene.commission(id).record().status,
            CommissionStatus::Reopened
        );
        assert_eq!(statuses(&scene), [EntryStatus::Cancelled; 2]);
    }
}
