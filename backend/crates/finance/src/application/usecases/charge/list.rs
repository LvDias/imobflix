use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails};
use crate::application::ports::FinanceMember;
use crate::enterprise::entities::ChargeStatus;

pub struct ListChargesRequest {
    pub book_id: Uuid,
    pub today: Date,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LateTotal {
    pub amount: i64,
    pub charges: u32,
}

pub struct ListChargesResponse {
    pub data: Vec<ChargeDetails>,
    pub late: LateTotal,
    pub late_deactivated: LateTotal,
    pub responsibles: Vec<FinanceMember>,
}

pub struct ListChargesUseCase {
    desk: ChargeDesk,
}

impl ListChargesUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListChargesRequest,
    ) -> Result<ListChargesResponse, UseCaseError> {
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let charges = self
            .desk
            .charge_repository
            .list(workspace_id, &[book_id])
            .await?;
        let mut data = self
            .desk
            .details(workspace_id, book_id, request.today, charges)
            .await?;
        data.sort_by_cached_key(|details| {
            (
                details.next_due_date.is_none(),
                details.next_due_date,
                details.charge.data().name.to_lowercase(),
                details.charge.id(),
            )
        });
        let late = |is_active| {
            data.iter()
                .filter(|details| {
                    details.status == ChargeStatus::Late
                        && details.charge.data().is_active == is_active
                })
                .fold(LateTotal::default(), |total, details| LateTotal {
                    amount: total.amount + details.late_total,
                    charges: total.charges + 1,
                })
        };
        let people = self.desk.people(workspace_id).await?;
        Ok(ListChargesResponse {
            late: late(true),
            late_deactivated: late(false),
            data,
            responsibles: people
                .into_iter()
                .filter(|person| person.book_ids.contains(&book_id))
                .map(|person| person.member)
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::ChargeData;
    use crate::test_support::member;

    #[tokio::test]
    async fn the_totals_never_mix_active_deactivated_and_ended_charges() {
        let scene = Scene::new();
        let named = |name: &str, change: fn(ChargeData) -> ChargeData| {
            scene.store(change(ChargeData {
                name: name.into(),
                paid_until: Some(date!(2025 - 11 - 10)),
                ..scene.data()
            }));
        };
        named("Encerrada", |data| ChargeData {
            ended_on: Some(date!(2025 - 12 - 20)),
            ..data
        });
        named("Em dia", |data| ChargeData {
            paid_until: None,
            ..data
        });
        named("Desativada", |data| ChargeData {
            is_active: false,
            ..data
        });
        named("Sem aviso", |data| ChargeData {
            notify: false,
            ..data
        });
        named("Atrasada", |data| data);
        scene.store(scene.personal_data());

        let use_case = ListChargesUseCase::new(scene.desk.clone());
        let request = || ListChargesRequest {
            book_id: scene.book_id(),
            today: TODAY,
        };
        let listed = use_case.handle(&scene.owner, request()).await.unwrap();
        let names: Vec<&str> = listed
            .data
            .iter()
            .map(|details| details.charge.data().name.as_str())
            .collect();
        assert_eq!(
            names,
            ["Atrasada", "Desativada", "Sem aviso", "Em dia", "Encerrada"]
        );
        let total = |amount, charges| LateTotal { amount, charges };
        assert_eq!(listed.late, total(60_000, 2));
        assert_eq!(listed.late_deactivated, total(30_000, 1));
        assert_eq!(listed.data[4].late_total, 15_000);
        for (actor, expected) in scene.visitors() {
            assert_eq!(status(use_case.handle(&actor, request()).await), expected);
        }
    }

    #[tokio::test]
    async fn only_who_opens_the_book_can_be_responsible_and_a_lost_one_is_shown_as_none() {
        let scene = Scene::new();
        scene.store(scene.data());
        let outsider = member(Uuid::now_v7());
        let list = async || {
            let request = ListChargesRequest {
                book_id: scene.book_id(),
                today: TODAY,
            };
            ListChargesUseCase::new(scene.desk.clone())
                .handle(&scene.owner, request)
                .await
                .unwrap()
        };
        let everyone = vec![scene.titular.clone(), scene.member.clone(), outsider];
        scene.members.set(scene.owner.workspace_id(), everyone);
        let listed = list().await;
        let expected = [scene.titular.clone(), scene.member.clone()];
        assert_eq!(listed.responsibles, expected);
        assert_eq!(listed.data[0].responsible, Some(scene.member.clone()));

        let again = member(scene.company_member.user_id());
        let everyone = vec![scene.titular.clone(), again];
        scene.members.set(scene.owner.workspace_id(), everyone);
        let listed = list().await;
        assert_eq!(listed.responsibles, std::slice::from_ref(&scene.titular));
        assert_eq!(listed.data[0].responsible, None);
    }
}
