pub mod accept;
pub mod get;
pub mod list_accepted;
pub mod update;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::MembershipRepository;
use crate::enterprise::entities::{Member, RULE_TEXT_VERSION, RuleAcceptance, Workspace};
use crate::enterprise::value_objects::{HoldDays, WorkspaceKind};

pub struct RuleAnswer {
    pub accepted: bool,
    pub text_version: i64,
    pub hold_days: i64,
}

#[derive(Debug)]
pub struct AgencyRule {
    pub hold_days: Option<HoldDays>,
    pub latest: Option<RuleAcceptance>,
}

pub fn ensure_answers(
    workspace: &Workspace,
    answer: Option<&RuleAnswer>,
) -> Result<HoldDays, UseCaseError> {
    let hold_days = workspace.hold_days().ok_or_else(|| {
        UseCaseError::Refused(
            "Esta imobiliária ainda não definiu o prazo da regra. Fale com quem administra a conta."
                .into(),
        )
    })?;
    let answer = answer
        .filter(|answer| answer.accepted)
        .ok_or_else(|| UseCaseError::validation("accepted", "Marque a caixa para aceitar."))?;
    if answer.text_version != i64::from(RULE_TEXT_VERSION) {
        return Err(rule_changed("text_version"));
    }
    if answer.hold_days != i64::from(hold_days.days()) {
        return Err(rule_changed("hold_days"));
    }
    Ok(hold_days)
}

pub fn rule_changed(field: &str) -> UseCaseError {
    UseCaseError::validation(field, "A regra mudou. Leia de novo antes de aceitar.")
}

async fn agency_member(
    actor: &Actor,
    membership_repository: &dyn MembershipRepository,
) -> Result<Member, UseCaseError> {
    membership_repository
        .find(actor.workspace_id(), actor.user_id())
        .await?
        .filter(|membership| membership.workspace_kind == WorkspaceKind::Agency)
        .map(|membership| membership.member)
        .ok_or(UseCaseError::Forbidden)
}
