pub mod answer;
pub mod list_open_proposals;
pub mod list_timeline;
pub mod register;
pub mod remove;
pub mod update;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Activity;
use crate::enterprise::value_objects::ProposalStatus;

fn require_change(actor: &Actor, activity: &Activity) -> Result<(), UseCaseError> {
    actor.require("customer:write")?;
    if activity.data().author_id == Some(actor.user_id()) {
        return Ok(());
    }
    actor.require("customer:manage")
}

fn has_answer(activity: &Activity) -> bool {
    activity
        .proposal()
        .is_some_and(|proposal| proposal.status != ProposalStatus::Open)
}

fn refuse_answered(activity: &Activity) -> Result<(), UseCaseError> {
    if has_answer(activity) {
        return Err(UseCaseError::Refused(
            "Esta proposta já tem uma resposta. Desfaça a resposta antes de mudar ou remover."
                .into(),
        ));
    }
    Ok(())
}

fn author_member_id(actor: &Actor, activity: &Activity) -> Option<Uuid> {
    actor
        .agency_member_id()
        .filter(|_| activity.data().author_id == Some(actor.user_id()))
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use uuid::Uuid;

    use crate::enterprise::entities::{Activity, ActivityContent, ActivityData, ActivityTarget};
    use crate::enterprise::value_objects::RecordKind;

    pub fn call(workspace_id: Uuid, author_id: Uuid) -> Activity {
        let now = clock::now();
        let data = ActivityData {
            author_id: Some(author_id),
            occurred_at: now,
            content: ActivityContent::Record {
                target: ActivityTarget::Contact(Uuid::now_v7()),
                kind: RecordKind::Call,
                text: Some("Texto reservado".into()),
                amount_cents: None,
                proposal: None,
            },
        };
        Activity::new(workspace_id, data, now).unwrap()
    }
}
