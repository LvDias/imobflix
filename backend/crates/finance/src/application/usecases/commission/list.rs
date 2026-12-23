use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{CommissionDesk, CommissionDetails};
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::CommissionStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionView {
    ToReview,
    Issues,
    Confirmed,
    Closed,
}

impl CommissionView {
    fn statuses(self) -> &'static [CommissionStatus] {
        match self {
            Self::ToReview => &[CommissionStatus::ToReview],
            Self::Issues => &[CommissionStatus::Issue],
            Self::Confirmed => &[CommissionStatus::Confirmed, CommissionStatus::Resolved],
            Self::Closed => &[CommissionStatus::Discarded, CommissionStatus::Reopened],
        }
    }
}

pub struct ListCommissionsRequest {
    pub view: CommissionView,
    pub page: PageRequest,
}

pub struct ListCommissionsResponse {
    pub data: Vec<CommissionDetails>,
    pub meta: PageMeta,
    pub to_review: u64,
    pub issues: u64,
}

pub struct ListCommissionsUseCase {
    desk: CommissionDesk,
}

impl ListCommissionsUseCase {
    pub fn new(desk: CommissionDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCommissionsRequest,
    ) -> Result<ListCommissionsResponse, UseCaseError> {
        let books = self.desk.business_books(actor).await?;
        let book_ids: Vec<Uuid> = books.iter().map(Book::id).collect();
        let repository = &self.desk.commission_repository;
        let workspace_id = actor.workspace_id();
        let counts = repository.counts(workspace_id, &book_ids).await?;
        let total = |view: CommissionView| {
            counts
                .iter()
                .filter(|(status, _)| view.statuses().contains(status))
                .map(|(_, count)| count)
                .sum()
        };
        let found = repository
            .list(
                workspace_id,
                &book_ids,
                request.view.statuses(),
                request.page,
            )
            .await?;
        Ok(ListCommissionsResponse {
            data: self.desk.details(actor, &books, found).await?,
            meta: request.page.meta(total(request.view)),
            to_review: total(CommissionView::ToReview),
            issues: total(CommissionView::Issues),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::commission::scene::{Scene, closed_deal, status};
    use crate::enterprise::value_objects::EntryStatus;

    fn request(view: CommissionView) -> ListCommissionsRequest {
        ListCommissionsRequest {
            view,
            page: PageRequest::default(),
        }
    }

    #[tokio::test]
    async fn each_person_sees_only_what_the_books_allow() {
        let scene = Scene::new();
        scene.close(&closed_deal(910_000)).await;
        let confirmed = scene.close(&closed_deal(800_000)).await;
        scene.confirm(confirmed, 2).await.unwrap();
        let use_case = ListCommissionsUseCase::new(scene.desk.clone());
        for visitor in scene.visitors() {
            let actor = visitor.actor;
            let listed = use_case
                .handle(&actor, request(CommissionView::ToReview))
                .await;
            let is_stranger = actor.workspace_id() != scene.owner.workspace_id();
            let expected = if is_stranger { 200 } else { visitor.waiting };
            assert_eq!(status(listed), expected);
            if expected != 200 {
                continue;
            }
            let listed = use_case
                .handle(&actor, request(CommissionView::Confirmed))
                .await
                .unwrap();
            let sees_it = visitor.confirmed == 409;
            assert_eq!(listed.data.len(), usize::from(sees_it));
            assert_eq!(listed.meta.total, u64::from(sees_it));
            assert_eq!(listed.to_review, u64::from(!is_stranger));
        }
    }

    #[tokio::test]
    async fn what_was_received_and_what_waits_come_from_the_entries_of_now() {
        let scene = Scene::new();
        let id = scene.close(&closed_deal(800_000)).await;
        scene.confirm(id, 2).await.unwrap();
        scene.change_entry(0, EntryStatus::Settled, None).await;
        let use_case = ListCommissionsUseCase::new(scene.desk.clone());
        let listed = use_case
            .handle(&scene.owner, request(CommissionView::Confirmed))
            .await
            .unwrap();
        let totals = listed.data[0].totals;
        assert_eq!((totals.settled_count, totals.received), (1, 400_000));
        assert_eq!((totals.pending_count, totals.pending), (1, 400_000));
    }

    #[tokio::test]
    async fn the_buyer_needs_customer_access_and_a_deal_that_cannot_be_read_hides_nothing_else() {
        let scene = Scene::new();
        let deal = closed_deal(800_000);
        scene.name_deal(&deal);
        scene.close(&deal).await;
        let use_case = ListCommissionsUseCase::new(scene.desk.clone());
        let handle = async |actor| {
            use_case
                .handle(actor, request(CommissionView::ToReview))
                .await
                .unwrap()
                .data
                .remove(0)
        };
        let name = handle(&scene.owner).await.deal.unwrap();
        assert_eq!(name.property_title.as_deref(), Some("Casa Inventada"));
        assert_eq!(name.buyer_name, None);
        let seller = scene.seller();
        let name = handle(&seller).await.deal.unwrap();
        assert_eq!(name.buyer_name.as_deref(), Some("Cliente Inventado"));
        scene.deals.fail();
        let unread = handle(&scene.owner).await;
        assert!(unread.deal.is_none());
        assert!(unread.commission.record().deal == deal);
    }
}
