use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{InvoiceDesk, PaymentDetails, card_of, ensure_active};
use crate::application::action::Action;
use crate::application::invoice_change::PaymentOrder;
use crate::enterprise::value_objects::Month;

pub struct PayInvoiceRequest {
    pub book_id: Uuid,
    pub card_id: Uuid,
    pub closing_on: Date,
    pub action_id: Uuid,
    pub total: i64,
    pub account_id: Uuid,
    pub date: Date,
    pub today: Date,
}

pub struct PayInvoiceResponse {
    pub data: PaymentDetails,
}

pub struct PayInvoiceUseCase {
    desk: InvoiceDesk,
}

impl PayInvoiceUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PayInvoiceRequest,
    ) -> Result<PayInvoiceResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let card = card_of(&catalog, request.card_id)?;
        let period = self
            .desk
            .calendar(card)
            .await?
            .closing_on(request.closing_on)
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let action = Action::new(actor, "invoice.pay", request.action_id);
        let done = self.desk.entry_list_repository.registered_by(&action);
        let id = if let Some(id) = done.await?.and_then(|ids| ids.first().copied()) {
            id
        } else {
            ensure_active(card, "Este cartão foi excluído.")?;
            if period.is_open(request.today) {
                let closing = period.closing_on;
                return Err(UseCaseError::Refused(format!(
                    "Você pode registrar o pagamento depois do fechamento, em {:02}/{:02}/{}.",
                    closing.day(),
                    u8::from(closing.month()),
                    closing.year()
                )));
            }
            if request.date > request.today || request.date.year() < *Month::YEARS.start() {
                return Err(UseCaseError::validation(
                    "date",
                    "Informe a data em que a fatura foi paga, até hoje.",
                ));
            }
            catalog
                .account(request.account_id)
                .filter(|account| !account.is_removed())
                .ok_or_else(|| {
                    UseCaseError::validation("account", "Escolha uma opção deste livro.")
                })?;
            let order = PaymentOrder {
                actor: actor.clone(),
                action,
                card: card.clone(),
                period,
                account_id: request.account_id,
                paid_on: request.date,
                expected_total: request.total,
            };
            self.desk.invoice_repository.pay(&order).await?
        };
        let data = self.desk.payment(&catalog, card, id).await?;
        if data.payment.closing_on != period.closing_on {
            return Err(UseCaseError::NotFound("invoice_payment"));
        }
        Ok(PayInvoiceResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, TODAY, field, message, status};
    use crate::enterprise::entities::{EntryData, InvoiceStatus};
    use crate::enterprise::value_objects::EntryStatus;
    use crate::test_support::owner;

    const CLOSING: Date = date!(2025 - 12 - 25);

    #[tokio::test]
    async fn paying_settles_what_was_pending_and_changes_nothing_else() {
        let scene = Scene::new();
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        scene.buy(date!(2025 - 12 - 25), 250).await;
        let open = scene.buy(date!(2025 - 12 - 26), 9).await;
        let paid = scene.pay(CLOSING, 350).await.unwrap();
        assert_eq!((paid.payment.total, paid.payment.entry_count), (350, 2));
        assert_eq!(
            (paid.payment.paid_on, paid.account.as_str()),
            (TODAY, "Conta")
        );

        assert_eq!(scene.entries.entries().len(), 3);
        let settled = scene.stored(bought.id());
        let expected = EntryData {
            status: EntryStatus::Settled,
            invoice_payment_id: Some(paid.payment.id),
            ..bought.data().clone()
        };
        assert!(*settled.data() == expected);
        assert!(scene.stored(open.id()) == open);
        let invoice = scene.invoice(CLOSING).await.unwrap();
        assert_eq!(invoice.summary.status, Some(InvoiceStatus::Paid));
        assert_eq!(invoice.payments, [paid]);
        let audited = &scene.invoices.events()[0].payload;
        assert_eq!(audited["entity"], "finance.invoice_payment");
        assert_eq!(audited["changes"]["amount_cents"], 350);
    }

    #[tokio::test]
    async fn a_repeated_request_pays_once_and_a_second_person_is_refused() {
        let scene = Scene::new();
        scene.buy(CLOSING, 100).await;
        let request = scene.payment(CLOSING, 100);
        let action_id = request.action_id;
        let use_case = PayInvoiceUseCase::new(scene.desk.clone());
        let first = use_case.handle(&scene.owner, request).await.unwrap().data;
        let repeated = |closing_on| PayInvoiceRequest {
            action_id,
            ..scene.payment(closing_on, 100)
        };
        let again = use_case.handle(&scene.owner, repeated(CLOSING)).await;
        assert_eq!(again.unwrap().data, first);
        let elsewhere = repeated(date!(2025 - 11 - 25));
        assert_eq!(status(use_case.handle(&scene.owner, elsewhere).await), 404);
        let second = use_case.handle(&scene.member, scene.payment(CLOSING, 100));
        assert_eq!(
            message(second.await),
            (409, "Esta fatura não tem nada a pagar.".into())
        );

        scene.undo(first.payment.id).await.unwrap();
        assert_eq!(
            status(use_case.handle(&scene.owner, repeated(CLOSING)).await),
            404
        );
    }

    #[tokio::test]
    async fn a_changed_total_answers_with_the_new_one_and_pays_nothing() {
        let scene = Scene::new();
        let bought = scene.buy(CLOSING, 100_000).await;
        scene.buy(CLOSING, 25_000).await;
        let expected = "A fatura mudou. O total agora é R$ 1.250,00. Confira antes de registrar.";
        let refused = scene.pay(CLOSING, 100_000).await;
        assert_eq!(message(refused), (409, expected.into()));
        assert!(scene.stored(bought.id()) == bought);
    }

    #[tokio::test]
    async fn an_open_invoice_a_wrong_field_and_a_removed_card_are_refused() {
        let scene = Scene::new();
        scene.buy(date!(2026 - 01 - 15), 100).await;
        scene.buy(CLOSING, 100).await;
        let open = date!(2026 - 01 - 25);
        let expected = "Você pode registrar o pagamento depois do fechamento, em 25/01/2026.";
        assert_eq!(message(scene.pay(open, 100).await), (409, expected.into()));
        let on_closing_day = PayInvoiceRequest {
            today: open,
            ..scene.payment(open, 100)
        };
        let use_case = PayInvoiceUseCase::new(scene.desk.clone());
        let refused = use_case.handle(&scene.owner, on_closing_day).await;
        assert_eq!(status(refused), 409);
        for (name, request) in [
            (
                "date",
                PayInvoiceRequest {
                    date: date!(2026 - 01 - 16),
                    ..scene.payment(CLOSING, 100)
                },
            ),
            (
                "date",
                PayInvoiceRequest {
                    date: date!(0202 - 01 - 10),
                    ..scene.payment(CLOSING, 100)
                },
            ),
            (
                "account",
                PayInvoiceRequest {
                    account_id: scene.catalog.card,
                    ..scene.payment(CLOSING, 100)
                },
            ),
        ] {
            let refused = use_case.handle(&scene.owner, request).await;
            assert_eq!(field(refused).as_deref(), Some(name));
        }
        for actor in [&owner(Uuid::now_v7()), &scene.outsider] {
            let refused = use_case.handle(actor, scene.payment(CLOSING, 100)).await;
            assert_eq!(status(refused), 404);
        }
        let not_a_closing = scene.pay(date!(2025 - 12 - 24), 100).await;
        assert_eq!(status(not_a_closing), 404);
        scene.remove_card();
        assert_eq!(status(scene.pay(CLOSING, 100).await), 409);
        assert!(scene.invoices.events().is_empty());
    }

    #[tokio::test]
    async fn what_entered_a_paid_invoice_later_is_paid_alone() {
        let scene = Scene::new();
        scene.buy(CLOSING, 125_000).await;
        let first = scene.pay(CLOSING, 125_000).await.unwrap();
        scene.buy(date!(2025 - 12 - 01), 9_000).await;
        let invoice = scene.invoice(CLOSING).await.unwrap();
        assert_eq!(invoice.summary.status, Some(InvoiceStatus::Late));
        let totals = invoice.summary.totals;
        assert_eq!((totals.pending, totals.settled), (9_000, 125_000));

        let second = scene.pay(CLOSING, 9_000).await.unwrap();
        assert_eq!(
            (second.payment.total, second.payment.entry_count),
            (9_000, 1)
        );
        let invoice = scene.invoice(CLOSING).await.unwrap();
        assert_eq!(invoice.payments, [first.clone(), second]);

        scene.undo(first.payment.id).await.unwrap();
        let totals = scene.invoice(CLOSING).await.unwrap().summary.totals;
        assert_eq!((totals.pending, totals.settled), (125_000, 9_000));
    }
}
