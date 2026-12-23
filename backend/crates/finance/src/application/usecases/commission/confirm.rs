use shared_kernel::{Actor, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{CommissionDesk, CommissionDetails};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Commission, Entry, EntryData, InstallmentPart};
use crate::enterprise::value_objects::{
    Amount, BookKind, EntryGroup, EntryOrigin, EntryStatus, Frequency, Month, PaymentMethod,
};

const TITLE_MAX: usize = 150;

#[derive(Clone)]
pub enum Installments {
    Equal { first_date: Date, count: u16 },
    Edited(Vec<InstallmentPart>),
}

pub struct ConfirmCommissionRequest {
    pub id: Uuid,
    pub book_id: Uuid,
    pub category_id: Uuid,
    pub amount: Amount,
    pub installments: Installments,
    pub accepts_difference: bool,
    pub now: OffsetDateTime,
}

pub struct ConfirmCommissionResponse {
    pub data: CommissionDetails,
}

pub struct ConfirmCommissionUseCase {
    desk: CommissionDesk,
}

impl ConfirmCommissionUseCase {
    pub fn new(desk: CommissionDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConfirmCommissionRequest,
    ) -> Result<ConfirmCommissionResponse, UseCaseError> {
        let book = self.desk.book_access.open(actor, request.book_id).await?;
        if book.kind() != BookKind::Business {
            return Err(UseCaseError::validation(
                "book",
                "Escolha um livro da empresa.",
            ));
        }
        let action = Action::new(actor, "commission.confirm", request.id);
        let registered = || self.desk.entry_list_repository.registered_by(&action);
        if registered().await?.is_none()
            && let Err(error) = self.confirm(actor, &request, &action).await
            && registered().await?.is_none()
        {
            return Err(error);
        }
        Ok(ConfirmCommissionResponse {
            data: self.desk.read(actor, request.id).await?,
        })
    }

    async fn confirm(
        &self,
        actor: &Actor,
        request: &ConfirmCommissionRequest,
        action: &Action,
    ) -> Result<(), UseCaseError> {
        let (before, _) = self.desk.find(actor, request.id).await?;
        let after = before.confirmed(request.book_id, request.amount, request.now)?;
        let parts = parts(request)?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), request.book_id)
            .await?;
        let data = EntryData {
            date: parts[0].date,
            description: self.description(actor, &before).await,
            category_id: request.category_id,
            subcategory_id: None,
            payment_method: PaymentMethod::Other,
            account_id: None,
            card_id: None,
            amount: request.amount,
            status: EntryStatus::Pending,
            frequency: Frequency::Once,
            note: None,
            external_reference: None,
            origin: EntryOrigin::Commission(request.id),
            transfer_id: None,
            invoice_payment_id: None,
        };
        let entries = Entry::installments(&catalog, data, &parts)?;
        if entries
            .iter()
            .any(|entry| entry.group() != EntryGroup::Income)
        {
            return Err(UseCaseError::validation(
                "category",
                "Escolha uma categoria de Receita.",
            ));
        }
        let batch = EntryBatch::new(actor).create(entries);
        self.desk
            .save(actor, &before, &after, &batch, Some(action))
            .await
    }

    async fn description(&self, actor: &Actor, commission: &Commission) -> String {
        let deal = &commission.record().deal;
        let mut names = self.desk.deal_names(actor, &[deal.deal_id]).await;
        let title = names
            .remove(&deal.deal_id)
            .and_then(|name| name.property_title);
        match title {
            Some(title) => {
                let title: String = title.chars().take(TITLE_MAX).collect();
                format!("Comissão: {title}")
            }
            None => {
                let (year, month, day) = deal.closed_on.to_calendar_date();
                let month = u8::from(month);
                format!("Comissão do negócio fechado em {day:02}/{month:02}/{year}")
            }
        }
    }
}

fn parts(request: &ConfirmCommissionRequest) -> Result<Vec<InstallmentPart>, UseCaseError> {
    let parts = match &request.installments {
        Installments::Equal { first_date, count } => {
            return InstallmentPart::split(*first_date, request.amount, *count);
        }
        Installments::Edited(parts) => parts.clone(),
    };
    if parts.is_empty() || parts.len() > usize::from(InstallmentPart::MAX) {
        return Err(UseCaseError::validation(
            "parts",
            "Informe de 1 a 120 parcelas.",
        ));
    }
    for (index, part) in parts.iter().enumerate() {
        if !Month::YEARS.contains(&part.date.year()) {
            return Err(UseCaseError::validation(
                &format!("parts[{index}].date"),
                "Informe uma data válida.",
            ));
        }
    }
    let sum: i64 = parts.iter().map(|part| part.amount.cents()).sum();
    if sum != request.amount.cents() && !request.accepts_difference {
        return Err(UseCaseError::validation(
            "accepts_difference",
            "A soma das parcelas é diferente do valor da comissão. Confira e confirme de novo.",
        ));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::commission::scene::{Scene, closed_deal, field, status};
    use crate::enterprise::value_objects::CommissionStatus;
    use crate::test_support::cents;

    fn part(date: Date, amount: i64) -> InstallmentPart {
        InstallmentPart {
            date,
            amount: cents(amount),
        }
    }

    fn created(scene: &Scene) -> Vec<(Date, i64)> {
        let entries = scene.entries.entries();
        entries
            .iter()
            .map(|entry| (entry.data().date, entry.data().amount.cents()))
            .collect()
    }

    #[tokio::test]
    async fn the_equal_split_loses_no_cent_and_a_repetition_creates_nothing() {
        let scene = Scene::new();
        let deal = closed_deal(100_000);
        scene.name_deal(&deal);
        let id = scene.close(&deal).await;
        for _ in 0..2 {
            let done = scene.confirm(id, 3).await.unwrap();
            assert_eq!(done.commission.record().status, CommissionStatus::Confirmed);
            assert_eq!(
                (done.totals.pending_count, done.totals.pending),
                (3, 100_000)
            );
        }
        assert_eq!(
            created(&scene),
            [
                (date!(2026 - 10 - 31), 33_334),
                (date!(2026 - 11 - 30), 33_333),
                (date!(2026 - 12 - 31), 33_333),
            ]
        );
        for (index, entry) in scene.entries.entries().iter().enumerate() {
            let data = entry.data();
            assert_eq!(data.status, EntryStatus::Pending);
            assert_eq!(data.origin, EntryOrigin::Commission(id));
            let expected = format!("Comissão: Casa Inventada ({}/3)", index + 1);
            assert_eq!(data.description, expected);
        }
        assert_eq!(scene.commissions.events().len(), 1);

        let other = ConfirmCommissionUseCase::new(scene.desk.clone())
            .handle(&scene.company_member, scene.confirmation(id, 3))
            .await;
        assert!(matches!(other, Err(UseCaseError::Refused(_))));
        assert_eq!(scene.entries.entries().len(), 3);
    }

    #[tokio::test]
    async fn edited_parts_enter_as_they_are_and_a_difference_needs_a_yes() {
        let scene = Scene::new();
        let id = scene.close(&closed_deal(800_000)).await;
        let use_case = ConfirmCommissionUseCase::new(scene.desk.clone());
        let parts = vec![
            part(date!(2027 - 01 - 10), 500_000),
            part(date!(2027 - 03 - 05), 290_000),
        ];
        let request = |accepts_difference| ConfirmCommissionRequest {
            installments: Installments::Edited(parts.clone()),
            accepts_difference,
            ..scene.confirmation(id, 1)
        };
        let refused = use_case.handle(&scene.owner, request(false)).await;
        assert_eq!(field(refused).as_deref(), Some("accepts_difference"));
        assert!(scene.entries.entries().is_empty());
        let done = use_case.handle(&scene.owner, request(true)).await.unwrap();
        assert_eq!(done.data.commission.record().amount, Some(cents(800_000)));
        assert_eq!(done.data.commission.record().deal.fee, 800_000);
        assert_eq!(done.data.totals.pending, 790_000);
        assert_eq!(
            created(&scene),
            [
                (date!(2027 - 01 - 10), 500_000),
                (date!(2027 - 03 - 05), 290_000)
            ]
        );
    }

    #[tokio::test]
    async fn an_invalid_choice_is_refused_on_its_field_and_nothing_is_created() {
        let scene = Scene::new();
        let id = scene.close(&closed_deal(800_000)).await;
        let use_case = ConfirmCommissionUseCase::new(scene.desk.clone());
        let base = || scene.confirmation(id, 1);
        let edited = |parts| Installments::Edited(parts);
        for (expected, request) in [
            (
                "book",
                ConfirmCommissionRequest {
                    book_id: scene.personal.book.book_id,
                    category_id: scene.personal.category(EntryGroup::Income),
                    ..base()
                },
            ),
            (
                "category",
                ConfirmCommissionRequest {
                    category_id: scene.catalog.category(EntryGroup::Contribution),
                    ..base()
                },
            ),
            (
                "category",
                ConfirmCommissionRequest {
                    category_id: scene.personal.category(EntryGroup::Income),
                    ..base()
                },
            ),
            (
                "installments",
                ConfirmCommissionRequest {
                    amount: cents(2),
                    ..scene.confirmation(id, 3)
                },
            ),
            ("installments", scene.confirmation(id, 121)),
            ("installments", scene.confirmation(id, 0)),
            (
                "parts",
                ConfirmCommissionRequest {
                    installments: edited(vec![]),
                    ..base()
                },
            ),
            (
                "parts[0].date",
                ConfirmCommissionRequest {
                    installments: edited(vec![part(date!(1800 - 01 - 01), 800_000)]),
                    ..base()
                },
            ),
        ] {
            let refused = use_case.handle(&scene.owner, request).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
        assert!(scene.entries.entries().is_empty());
        assert_eq!(scene.commission(id).record().version, 1);
    }

    #[tokio::test]
    async fn the_longest_title_still_fits_and_without_one_the_closing_date_names_it() {
        let scene = Scene::new();
        let mut deal = closed_deal(800_000);
        let id = scene.close(&deal).await;
        scene.confirm(id, 1).await.unwrap();
        let entry = scene.entries.entries().remove(0);
        assert_eq!(
            entry.data().description,
            "Comissão do negócio fechado em 22/12/2026"
        );
        deal.closing_id = Uuid::now_v7();
        deal.deal_id = Uuid::now_v7();
        scene.title_deal(&deal, &"ã".repeat(200));
        let id = scene.close(&deal).await;
        scene.confirm(id, 120).await.unwrap();
        assert_eq!(scene.entries.entries().len(), 121);
    }

    #[tokio::test]
    async fn only_who_opens_the_chosen_book_confirms() {
        let scene = Scene::new();
        let use_case = ConfirmCommissionUseCase::new(scene.desk.clone());
        for visitor in scene.visitors() {
            let id = scene.close(&closed_deal(800_000)).await;
            let before = scene.entries.entries().len();
            let request = scene.confirmation(id, 1);
            let done = use_case.handle(&visitor.actor, request).await;
            assert_eq!(status(done), visitor.confirms);
            let created = scene.entries.entries().len() - before;
            assert_eq!(created, usize::from(visitor.confirms == 200));
        }
    }
}
