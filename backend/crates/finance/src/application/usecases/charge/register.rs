use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails, ChargeFields, audit_fields};
use crate::application::action::Action;
use crate::application::audit::{self, FinanceEntity};
use crate::enterprise::entities::{ChargeData, RecurringCharge};

pub struct RegisterChargeRequest {
    pub book_id: Uuid,
    pub action_id: Uuid,
    pub today: Date,
    pub fields: ChargeFields,
    pub external_reference: Option<String>,
}

pub struct RegisterChargeResponse {
    pub data: ChargeDetails,
}

pub struct RegisterChargeUseCase {
    desk: ChargeDesk,
}

impl RegisterChargeUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterChargeRequest,
    ) -> Result<RegisterChargeResponse, UseCaseError> {
        actor.require_change()?;
        let (book_id, today) = (request.book_id, request.today);
        self.desk.book_access.open(actor, book_id).await?;
        let action = Action::new(actor, "charge.register", request.action_id);
        let registered = self.desk.charge_repository.registered_by(&action);
        let id = match registered.await? {
            Some(id) => id,
            None => self.create(actor, request, &action).await?,
        };
        let charge = self.desk.find(actor, book_id, id).await?;
        Ok(RegisterChargeResponse {
            data: self.desk.details_of(today, charge).await?,
        })
    }

    async fn create(
        &self,
        actor: &Actor,
        request: RegisterChargeRequest,
        action: &Action,
    ) -> Result<Uuid, UseCaseError> {
        let fields = request.fields;
        let data = ChargeData {
            name: fields.name,
            payment_method: fields.payment_method,
            card_id: fields.card_id,
            amount: fields.amount,
            schedule: fields.schedule,
            category_id: fields.category_id,
            subcategory_id: fields.subcategory_id,
            responsible_id: fields.responsible_id,
            is_active: true,
            notify: fields.notify,
            starts_on: request.today,
            paid_until: fields.paid_until,
            ended_on: None,
            external_reference: request.external_reference,
            enters_on_due: fields.enters_on_due.unwrap_or(false),
            enters_from: None,
        }
        .entering_from(request.today);
        let data = self.desk.checked(actor, request.book_id, data).await?;
        let charge = RecurringCharge::new(actor.workspace_id(), request.book_id, data)?;
        let event = audit::created(
            actor,
            FinanceEntity::RecurringCharge,
            charge.id(),
            audit_fields(&charge),
        )?;
        self.desk
            .charge_repository
            .create(&charge, action, &event)
            .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, field, status};
    use crate::enterprise::entities::ChargeStatus;
    use crate::enterprise::value_objects::{EntryGroup, PaymentMethod};
    use crate::test_support::{Catalog, member};

    #[tokio::test]
    async fn a_charge_starts_active_with_its_dates_and_is_recorded() {
        let scene = Scene::new();
        let created = scene.register(scene.data()).await.unwrap();
        assert_eq!(created.status, ChargeStatus::UpToDate);
        assert_eq!(created.next_due_date, Some(date!(2026 - 02 - 10)));
        assert_eq!(created.next_notice_date, Some(date!(2026 - 02 - 05)));
        assert_eq!(created.late_count, 0);
        assert_eq!(created.category, "Categoria expense");
        assert_eq!(created.responsible, Some(scene.member.clone()));
        assert!(created.charge.data().is_active);

        let late = ChargeData {
            paid_until: Some(date!(2025 - 10 - 10)),
            ..scene.data()
        };
        let late = scene.register(late).await.unwrap();
        assert_eq!((late.late_count, late.late_total), (3, 45_000));
        assert_eq!(scene.charges.events().len(), 2);
    }

    #[tokio::test]
    async fn the_audit_of_a_charge_keeps_its_values_and_not_its_texts() {
        let scene = Scene::new();
        let data = ChargeData {
            name: "Aluguel de Pessoa Inventada".into(),
            external_reference: Some("Recibo de Pessoa Inventada".into()),
            ..scene.data()
        };
        scene.register(data).await.unwrap();
        let event = &scene.charges.events()[0];
        let changes = &event.payload["changes"];
        assert_eq!(changes["name"], json!({ "changed": true }));
        assert_eq!(changes["external_reference"], json!({ "changed": true }));
        assert_eq!(changes["amount_cents"], 15_000);
        assert!(!event.payload.to_string().contains("Pessoa"));
    }

    #[tokio::test]
    async fn the_same_action_creates_one_charge() {
        let scene = Scene::new();
        let use_case = RegisterChargeUseCase::new(scene.desk.clone());
        let action_id = Uuid::now_v7();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let request = RegisterChargeRequest {
                action_id,
                ..scene.request(scene.data())
            };
            let created = use_case.handle(&scene.owner, request).await.unwrap();
            ids.push(created.data.charge.id());
        }
        assert_eq!(ids[0], ids[1]);
        assert_eq!(scene.charges.charges().len(), 1);
    }

    #[tokio::test]
    async fn an_invalid_field_is_refused_on_its_name() {
        let scene = Scene::new();
        let base = scene.data();
        let other = Catalog::new();
        let outsider = member(Uuid::now_v7());
        let mut people = vec![scene.titular.clone(), scene.member.clone()];
        people.push(outsider.clone());
        scene.members.set(scene.owner.workspace_id(), people);
        for (expected, data) in [
            (
                "name",
                ChargeData {
                    name: " ".into(),
                    ..base.clone()
                },
            ),
            (
                "category",
                ChargeData {
                    category_id: scene.catalog.category(EntryGroup::Income),
                    ..base.clone()
                },
            ),
            (
                "category",
                ChargeData {
                    category_id: other.category(EntryGroup::Expense),
                    ..base.clone()
                },
            ),
            (
                "subcategory",
                ChargeData {
                    subcategory_id: Some(other.subcategory),
                    ..base.clone()
                },
            ),
            (
                "card",
                ChargeData {
                    payment_method: PaymentMethod::CreditCard,
                    ..base.clone()
                },
            ),
            (
                "card",
                ChargeData {
                    payment_method: PaymentMethod::CreditCard,
                    card_id: Some(other.card),
                    ..base.clone()
                },
            ),
            (
                "paid_until",
                ChargeData {
                    paid_until: Some(date!(1899 - 12 - 31)),
                    ..base.clone()
                },
            ),
            (
                "responsible",
                ChargeData {
                    responsible_id: outsider.id,
                    ..base.clone()
                },
            ),
            (
                "responsible",
                ChargeData {
                    responsible_id: Uuid::now_v7(),
                    ..base.clone()
                },
            ),
        ] {
            assert_eq!(field(scene.register(data).await).as_deref(), Some(expected));
        }
        assert!(scene.charges.charges().is_empty());
    }

    #[tokio::test]
    async fn only_who_opens_the_book_registers_in_it() {
        let scene = Scene::new();
        let use_case = RegisterChargeUseCase::new(scene.desk.clone());
        for (actor, expected) in scene.visitors() {
            let result = use_case.handle(&actor, scene.request(scene.data())).await;
            assert_eq!(status(result), expected);
        }
        assert_eq!(TODAY, scene.request(scene.data()).today);
    }
}
