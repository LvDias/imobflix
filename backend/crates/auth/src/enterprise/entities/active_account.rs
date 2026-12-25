use uuid::Uuid;

use crate::enterprise::entities::Member;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveAccount {
    Chosen(Member),
    /// Chosen too, but nothing of it opens.
    Suspended(Member),
    ChoiceRequired,
    Missing,
}

impl ActiveAccount {
    pub fn resolve(recorded: Option<Uuid>, mut members: Vec<Member>) -> Self {
        if members.is_empty() {
            return Self::Missing;
        }
        let chosen = match recorded {
            None if members.len() == 1 => members.pop(),
            recorded => members
                .into_iter()
                .find(|member| Some(member.workspace_id()) == recorded),
        };
        chosen.map_or(Self::ChoiceRequired, Self::Chosen)
    }

    pub fn unless_suspended(self, suspended: &[Uuid]) -> Self {
        match self {
            Self::Chosen(member) if suspended.contains(&member.workspace_id()) => {
                Self::Suspended(member)
            }
            account => account,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::MemberData;
    use crate::enterprise::value_objects::{Role, WorkspaceKind};

    #[test]
    fn only_a_recorded_account_or_the_single_one_is_active() {
        let [a, b] = [Uuid::now_v7(), Uuid::now_v7()].map(|workspace_id| {
            Member::new(MemberData {
                workspace_id,
                workspace_kind: WorkspaceKind::Individual,
                user_id: Uuid::now_v7(),
                role: Role::Broker,
                finance_granted: false,
            })
            .unwrap()
        });
        let lost = Some(Uuid::now_v7());
        let both = || vec![a.clone(), b.clone()];
        let chosen = |member: &Member| ActiveAccount::Chosen(member.clone());

        for (recorded, members, expected) in [
            (None, vec![], ActiveAccount::Missing),
            (lost, vec![], ActiveAccount::Missing),
            (None, vec![a.clone()], chosen(&a)),
            (None, both(), ActiveAccount::ChoiceRequired),
            (Some(b.workspace_id()), both(), chosen(&b)),
            (lost, vec![a.clone()], ActiveAccount::ChoiceRequired),
            (lost, both(), ActiveAccount::ChoiceRequired),
        ] {
            assert_eq!(ActiveAccount::resolve(recorded, members), expected);
        }

        let suspended = [b.workspace_id()];
        for (account, expected) in [
            (chosen(&a), chosen(&a)),
            (chosen(&b), ActiveAccount::Suspended(b.clone())),
            (ActiveAccount::ChoiceRequired, ActiveAccount::ChoiceRequired),
            (ActiveAccount::Missing, ActiveAccount::Missing),
        ] {
            assert_eq!(account.unless_suspended(&suspended), expected);
        }
    }
}
