pub mod accept;
pub mod list;
pub mod open;
pub mod register;
pub mod remove;
pub mod resend;

mod token;

pub use token::InvitationToken;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::application::repositories::traits::WorkspaceRepository;
use crate::enterprise::entities::{Invitation, Workspace};
use crate::enterprise::value_objects::Role;

async fn workspace_of(
    workspace_repository: &dyn WorkspaceRepository,
    id: Uuid,
) -> Result<Workspace, UseCaseError> {
    workspace_repository
        .find_by_id(id)
        .await?
        .ok_or(UseCaseError::NotFound("workspace"))
}

pub fn cancellation(actor: &Actor, invitation: &Invitation) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(
        actor,
        AuditAction::Deleted,
        "invitation",
        invitation.id(),
        AuditChanges::new()
            .masked("email", invitation.email().address())
            .value("role", invitation.role().as_str()),
    )
    .into_event(invitation.workspace_id())
}

async fn send_invitation(
    email_gateway: &dyn EmailGateway,
    web_url: &str,
    workspace: &Workspace,
    invitation: &Invitation,
    token: &InvitationToken,
) -> Result<(), UseCaseError> {
    let role = match invitation.role() {
        Role::Owner => "Titular",
        Role::Admin => "Administrador",
        Role::Broker => "Corretor",
        Role::Finance => "Financeiro",
        Role::Assistant => "Assistente",
    };
    let name = workspace.name();
    let token = token.as_str();
    email_gateway
        .send(&EmailMessage {
            id: Uuid::now_v7(),
            to: invitation.email().address().to_string(),
            subject: "Você recebeu um convite no Imobflix".into(),
            text: format!(
                "Você foi convidado para participar da conta \"{name}\" no Imobflix, no papel de {role}.\n\n\
                 Para ver o convite, abra o link:\n{web_url}/convite#token={token}\n\n\
                 O convite vale por 7 dias e só funciona com este e-mail. \
                 Se você não esperava por ele, ignore esta mensagem. \
                 O Imobflix nunca pede sua senha ou código por e-mail.\n"
            ),
        })
        .await
}
