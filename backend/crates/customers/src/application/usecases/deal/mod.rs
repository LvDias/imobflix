pub mod board;
#[cfg(test)]
mod development_tests;
pub mod get;
pub mod list;
pub mod place;
mod property_link;
pub mod register;
pub mod remove;
pub mod update;

use shared_kernel::{Actor, UseCaseError};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{FloorPlanLink, Member};
use crate::application::queries::{AssigneeFilter, DealCard, DealFilter, SourceFilter};
use crate::enterprise::value_objects::FunnelKind;
use crate::enterprise::value_objects::text::{self, TITLE};

const MAX_ASSIGNEES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssigneeChoice {
    Me,
    Nobody,
    Member(Uuid),
}

#[derive(Default)]
pub struct DealSearch {
    pub assignee: Option<AssigneeChoice>,
    pub label_id: Option<Uuid>,
    pub source: Option<SourceFilter>,
    pub property: Option<String>,
    pub customer: Option<String>,
    pub funnel: Option<FunnelKind>,
}

impl DealSearch {
    fn into_filter(self, actor: &Actor, members: &[Member]) -> Result<DealFilter, UseCaseError> {
        Ok(DealFilter {
            assignee: self.assignee.map(|choice| match choice {
                AssigneeChoice::Me => AssigneeFilter::User(actor.user_id()),
                AssigneeChoice::Nobody => {
                    AssigneeFilter::NobodyOf(active(members).map(|member| member.user_id).collect())
                }
                AssigneeChoice::Member(id) => active(members)
                    .find(|member| member.id == id)
                    .map_or(AssigneeFilter::NoMatch, |member| {
                        AssigneeFilter::User(member.user_id)
                    }),
            }),
            label_id: self.label_id,
            source: self.source,
            property: text::line("property", self.property, TITLE)?,
            customer: text::line("customer", self.customer, TITLE)?,
            funnel: self.funnel,
            ..DealFilter::default()
        })
    }
}

#[derive(Clone)]
pub struct CardView {
    pub card: DealCard,
    pub assignees: Vec<Member>,
    pub is_late: bool,
    pub stopped_days: Option<i64>,
    /// None too when the reader does not see developments.
    pub floor_plan: Option<FloorPlanLink>,
}

impl CardView {
    fn new(
        card: DealCard,
        members: &[Member],
        now: OffsetDateTime,
        stopped_after: Duration,
        floor_plans: &[FloorPlanLink],
    ) -> Self {
        Self {
            floor_plan: floor_plans
                .iter()
                .find(|plan| Some(plan.id) == card.floor_plan_id)
                .copied(),
            assignees: card
                .assignees
                .iter()
                .filter_map(|user_id| active(members).find(|member| member.user_id == *user_id))
                .cloned()
                .collect(),
            is_late: card.is_late(now),
            stopped_days: card.stopped_days(now, stopped_after),
            card,
        }
    }
}

fn active(members: &[Member]) -> impl Iterator<Item = &Member> {
    members.iter().filter(|member| member.is_active)
}

fn assigned_users(members: &[Member], ids: &[Uuid]) -> Result<Vec<Uuid>, UseCaseError> {
    if ids.len() > MAX_ASSIGNEES {
        return Err(UseCaseError::validation(
            "assignee_ids",
            "Escolha no máximo 20 responsáveis.",
        ));
    }
    ids.iter()
        .map(|id| {
            active(members)
                .find(|member| member.id == *id)
                .map(|member| member.user_id)
                .ok_or_else(|| {
                    UseCaseError::validation(
                        "assignee_ids",
                        "Escolha responsáveis que fazem parte da conta.",
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{actor, member};

    #[test]
    fn a_choice_of_person_reaches_only_who_is_in_the_workspace_now() {
        let me = actor(Uuid::now_v7(), &[]);
        let here = member("Ana Inventada", true);
        let left = member("Bia Inventada", false);
        let members = [here.clone(), left.clone()];
        for (choice, expected) in [
            (AssigneeChoice::Me, AssigneeFilter::User(me.user_id())),
            (
                AssigneeChoice::Nobody,
                AssigneeFilter::NobodyOf(vec![here.user_id]),
            ),
            (
                AssigneeChoice::Member(here.id),
                AssigneeFilter::User(here.user_id),
            ),
            (AssigneeChoice::Member(left.id), AssigneeFilter::NoMatch),
            (
                AssigneeChoice::Member(Uuid::now_v7()),
                AssigneeFilter::NoMatch,
            ),
        ] {
            let search = DealSearch {
                assignee: Some(choice),
                ..DealSearch::default()
            };
            let filter = search.into_filter(&me, &members).unwrap();
            assert_eq!(filter.assignee, Some(expected));
        }
    }

    #[test]
    fn people_in_charge_are_at_most_twenty_current_members() {
        let here = member("Ana Inventada", true);
        let left = member("Bia Inventada", false);
        let members = [here.clone(), left.clone()];
        assert_eq!(
            assigned_users(&members, &[here.id]).unwrap(),
            [here.user_id]
        );
        for ids in [
            vec![here.id; 21],
            vec![here.id, left.id],
            vec![Uuid::now_v7()],
            vec![here.user_id],
        ] {
            let error = assigned_users(&members, &ids).unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("assignee_ids"));
        }
    }
}
