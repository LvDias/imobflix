use serde_json::json;
use time::macros::date;

use super::*;
use crate::application::usecases::commission::review::ReviewStep;
use crate::application::usecases::commission::scene::{Scene, closed_deal, field, status};
use crate::enterprise::entities::{ClosedDeal, ShareInput};
use crate::enterprise::value_objects::{Amount, CommissionIssue, CommissionStatus};

fn partner(share: ShareInput) -> PartnerData {
    PartnerData {
        name: "Corretora Inventada".into(),
        creci: "12345-F".into(),
        creci_state: "GO".into(),
        share,
    }
}

fn percentage(value: &str) -> ShareInput {
    ShareInput::Percentage(value.into())
}

fn passed_on() -> PartnerStep {
    PartnerStep::PassOn {
        date: date!(2026 - 11 - 05),
        account_id: None,
    }
}

impl Scene {
    fn share_step(&self, share: ShareInput) -> PartnerStep {
        PartnerStep::Save {
            partner: partner(share),
            category_id: self.catalog.category(EntryGroup::Expense),
            date: date!(2026 - 11 - 02),
        }
    }

    async fn partner_as(
        &self,
        actor: &Actor,
        id: Uuid,
        version: i32,
        step: PartnerStep,
    ) -> Result<CommissionDetails, UseCaseError> {
        ChangePartnerUseCase::new(self.desk.clone())
            .handle(actor, ChangePartnerRequest { id, version, step })
            .await
            .map(|response| response.data)
    }

    async fn partner(
        &self,
        id: Uuid,
        step: PartnerStep,
    ) -> Result<CommissionDetails, UseCaseError> {
        let version = self.commission(id).record().version;
        self.partner_as(&self.owner, id, version, step).await
    }

    /// What the book counts: the income and the expense, with what still waits.
    fn totals(&self) -> (i64, i64) {
        let sum = |group| {
            self.entries
                .entries()
                .iter()
                .filter(|entry| entry.group() == group)
                .filter(|entry| entry.data().status != EntryStatus::Cancelled)
                .map(|entry| entry.data().amount.cents())
                .sum()
        };
        (sum(EntryGroup::Income), sum(EntryGroup::Expense))
    }
}

#[tokio::test]
async fn the_commission_stays_whole_and_the_share_is_one_expense_from_waiting_to_passed_on() {
    let scene = Scene::new();
    let deal = closed_deal(1_000_000);
    scene.name_deal(&deal);
    let id = scene.close(&deal).await;
    scene.confirm(id, 3).await.unwrap();
    let income = scene.entries.entries();
    assert_eq!(scene.totals(), (1_000_000, 0));

    let step = scene.share_step(percentage("40"));
    let saved = scene.partner(id, step).await.unwrap();
    assert_eq!(scene.totals(), (1_000_000, 400_000));
    let share = saved.share.unwrap();
    assert_eq!(share.data().status, EntryStatus::Pending);
    assert_eq!(share.data().origin, EntryOrigin::CommissionShare(id));
    let description = &share.data().description;
    assert_eq!(description, "Repasse da comissão: Casa Inventada");
    assert_eq!(saved.totals.pending, 1_000_000);
    assert_eq!(saved.totals.pending_count, 3);

    for _ in 0..2 {
        let done = scene.partner(id, passed_on()).await.unwrap();
        let share = done.share.unwrap();
        assert_eq!(share.data().status, EntryStatus::Settled);
        assert_eq!(share.data().date, date!(2026 - 11 - 05));
        assert_eq!(done.totals.settled_count, 0);
        assert_eq!(scene.totals(), (1_000_000, 400_000));
    }
    let version = scene.commission(id).record().version;
    assert_eq!(version, 4, "the repetition saved nothing");
    assert!(scene.entries.entries()[..3] == income[..]);
}

#[tokio::test]
async fn a_commission_without_a_partner_keeps_its_entries_and_its_record() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(800_000)).await;
    let details = scene.confirm(id, 1).await.unwrap();
    assert!(details.share.is_none());
    let (before, entries) = (scene.commission(id), scene.entries.entries());
    scene.partner(id, PartnerStep::Remove).await.unwrap();
    for step in [passed_on(), PartnerStep::UndoPassing] {
        let refused = scene.partner(id, step).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    }
    assert!(scene.commission(id) == before);
    assert!(scene.entries.entries() == entries);
}

#[tokio::test]
async fn a_change_replaces_the_share_and_a_removal_takes_it_out_with_the_partner() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(1_000_001)).await;
    scene.confirm(id, 1).await.unwrap();
    for (share, expected) in [
        (percentage("50"), 500_001),
        (percentage("33.3333"), 333_333),
        (ShareInput::Amount(1_000_001), 1_000_001),
        (ShareInput::Amount(1), 1),
    ] {
        let step = scene.share_step(share);
        let saved = scene.partner(id, step).await.unwrap();
        let record = saved.commission.record();
        let kept = record.partner.as_ref().map(|partner| partner.share);
        assert_eq!(kept.map(Amount::cents), Some(expected));
        assert_eq!(scene.totals(), (1_000_001, expected));
    }
    let too_much = scene.share_step(ShareInput::Amount(1_000_002));
    let refused = scene.partner(id, too_much).await;
    assert_eq!(field(refused).as_deref(), Some("amount"));
    let income = PartnerStep::Save {
        partner: partner(ShareInput::Amount(5)),
        category_id: scene.catalog.category(EntryGroup::Income),
        date: date!(2026 - 11 - 02),
    };
    let refused = scene.partner(id, income).await;
    assert_eq!(field(refused).as_deref(), Some("category"));

    let removed = scene.partner(id, PartnerStep::Remove).await.unwrap();
    assert!(removed.commission.record().partner.is_none());
    assert_eq!(scene.totals(), (1_000_001, 0));
    assert_eq!(scene.entries.entries().len(), 1);
}

#[tokio::test]
async fn what_was_passed_on_changes_only_after_it_is_undone() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(100_000)).await;
    scene.confirm(id, 1).await.unwrap();
    let save = |cents| scene.share_step(ShareInput::Amount(cents));
    scene.partner(id, save(40_000)).await.unwrap();
    let step = PartnerStep::PassOn {
        date: date!(2026 - 11 - 05),
        account_id: Some(scene.catalog.account),
    };
    let done = scene.partner(id, step).await.unwrap();
    let share = done.share.unwrap();
    assert_eq!(share.data().account_id, Some(scene.catalog.account));
    for step in [save(50_000), PartnerStep::Remove] {
        let refused = scene.partner(id, step).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    }
    assert_eq!(scene.totals(), (100_000, 40_000));

    let step = PartnerStep::PassOn {
        date: date!(2026 - 11 - 06),
        account_id: None,
    };
    scene.partner(id, step).await.unwrap();
    let undone = scene.partner(id, PartnerStep::UndoPassing).await.unwrap();
    let share = undone.share.unwrap();
    assert_eq!(share.data().status, EntryStatus::Pending);
    assert_eq!(share.data().date, date!(2026 - 11 - 02), "the planned day");
    assert_eq!(share.data().account_id, None);
    scene.partner(id, save(50_000)).await.unwrap();
    assert_eq!(scene.totals(), (100_000, 50_000));
}

#[tokio::test]
async fn a_lost_answer_repeats_well_and_an_old_version_is_a_conflict() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(100_000)).await;
    scene.confirm(id, 1).await.unwrap();
    let old = scene.commission(id).record().version;
    let owner = &scene.owner;
    let save = |cents| scene.share_step(ShareInput::Amount(cents));
    for _ in 0..2 {
        let saved = scene.partner_as(owner, id, old, save(40_000)).await;
        assert_eq!(saved.unwrap().commission.record().version, old + 1);
    }
    for step in [save(50_000), passed_on(), PartnerStep::Remove] {
        let stale = scene.partner_as(owner, id, old, step).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
    }
    assert_eq!(scene.totals(), (100_000, 40_000));
    for _ in 0..2 {
        let removed = scene.partner_as(owner, id, old + 1, PartnerStep::Remove);
        assert!(removed.await.unwrap().share.is_none());
    }
    assert_eq!(scene.totals(), (100_000, 0));
}

#[tokio::test]
async fn only_who_opens_the_book_records_a_partner_and_only_after_the_confirmation() {
    let scene = Scene::new();
    let waiting = scene.close(&closed_deal(100_000)).await;
    let step = scene.share_step(ShareInput::Amount(1));
    let refused = scene.partner(waiting, step.clone()).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    for visitor in scene.visitors() {
        let id = scene.close(&closed_deal(100_000)).await;
        scene.confirm(id, 1).await.unwrap();
        let version = scene.commission(id).record().version;
        // Who may open it gets 409 for a second review, and may change the partner.
        let expected = if visitor.confirmed == 409 {
            200
        } else {
            visitor.confirmed
        };
        for (version, step) in [
            (version, step.clone()),
            (version + 1, passed_on()),
            (version + 2, PartnerStep::UndoPassing),
            (version + 3, PartnerStep::Remove),
        ] {
            let result = scene.partner_as(&visitor.actor, id, version, step).await;
            assert_eq!(status(result), expected);
        }
    }
}

#[tokio::test]
async fn the_audit_has_the_amounts_and_never_who_the_partner_is() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(100_000)).await;
    scene.confirm(id, 1).await.unwrap();
    let step = scene.share_step(percentage("40"));
    scene.partner(id, step).await.unwrap();
    let events = scene.commissions.events();
    let changes = &events.last().unwrap().payload["changes"];
    assert_eq!(changes["partner_share_cents"], json!([null, 40_000]));
    assert_eq!(changes["partner_percentage"], json!([null, "40"]));
    for name in ["partner_name", "partner_creci", "partner_creci_state"] {
        assert!(changes.get(name).is_some(), "{name}");
    }
    scene.partner(id, passed_on()).await.unwrap();
    assert_eq!(scene.commissions.events().len(), events.len());
    let entries = scene.entries.events();
    let changes = &entries.last().unwrap().payload["changes"];
    assert_eq!(changes["status"], json!(["pending", "settled"]));
    for event in entries.iter().chain(&events) {
        let text = event.payload.to_string();
        assert!(!text.contains("Corretora") && !text.contains("12345-F"));
    }
}

#[tokio::test]
async fn a_reopened_deal_cancels_a_waiting_share_and_keeps_one_passed_on() {
    let scene = Scene::new();
    for is_passed_on in [false, true] {
        let deal = closed_deal(100_000);
        let id = scene.close(&deal).await;
        scene.confirm(id, 2).await.unwrap();
        let step = scene.share_step(ShareInput::Amount(40_000));
        scene.partner(id, step.clone()).await.unwrap();
        if is_passed_on {
            scene.partner(id, passed_on()).await.unwrap();
        }
        let before = scene.totals();
        scene.reopen(&deal).await.unwrap();
        let record = scene.commission(id).record().clone();
        if is_passed_on {
            assert_eq!(record.issue, Some(CommissionIssue::PassedOn));
            assert_eq!(scene.totals(), before);
            scene.review(id, ReviewStep::Resolve).await.unwrap();
            let again = ClosedDeal {
                closing_id: Uuid::now_v7(),
                ..deal
            };
            scene.close(&again).await;
            let waiting = scene.list_to_review().await;
            assert!(waiting[0].has_other_issue, "the share is still in the book");
            scene.partner(id, PartnerStep::UndoPassing).await.unwrap();
            assert!(!scene.list_to_review().await[0].has_other_issue);
        } else {
            assert_eq!(record.status, CommissionStatus::Reopened);
            assert_eq!(scene.totals(), (0, 0));
            for step in [step, passed_on()] {
                let refused = scene.partner(id, step).await;
                assert!(matches!(refused, Err(UseCaseError::Refused(_))));
            }
        }
        let removed = scene.partner(id, PartnerStep::Remove).await.unwrap();
        assert!(removed.commission.record().partner.is_none());
        assert!(removed.share.is_none());
    }
}

#[tokio::test]
async fn a_share_linked_to_a_transfer_asks_to_undo_the_link_first() {
    let scene = Scene::new();
    let id = scene.close(&closed_deal(100_000)).await;
    scene.confirm(id, 1).await.unwrap();
    let save = |cents| scene.share_step(ShareInput::Amount(cents));
    scene.partner(id, save(40_000)).await.unwrap();
    let transfer_id = Some(Uuid::now_v7());
    scene
        .change_entry(1, EntryStatus::Pending, transfer_id)
        .await;
    for step in [save(1), passed_on(), PartnerStep::Remove] {
        let refused = scene.partner(id, step).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    }
    assert_eq!(scene.totals(), (100_000, 40_000));
}
