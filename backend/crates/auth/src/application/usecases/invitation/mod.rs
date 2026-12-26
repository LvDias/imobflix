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
use crate::application::usecases::questions_to;
use crate::enterprise::entities::{Invitation, Workspace};
use crate::enterprise::value_objects::{Email, Role};

async fn workspace_of(
    workspace_repository: &dyn WorkspaceRepository,
    id: Uuid,
) -> Result<Workspace, UseCaseError> {
    workspace_repository
        .find_by_id(id)
        .await?
        .ok_or(UseCaseError::NotFound("workspace"))
}

fn ensure_invites_to_own_account(
    only: Option<&[Uuid]>,
    workspace_id: Uuid,
) -> Result<(), UseCaseError> {
    if only.is_none_or(|accounts| accounts.contains(&workspace_id)) {
        return Ok(());
    }
    Err(UseCaseError::validation(
        "kind",
        "Com o cadastro fechado, esta conta não convida alguém para criar a própria conta.",
    ))
}

pub fn cancellation(actor: &Actor, invitation: &Invitation) -> Result<OutboxEvent, UseCaseError> {
    record(actor, AuditAction::Deleted, invitation)
}

fn record(
    actor: &Actor,
    action: AuditAction,
    invitation: &Invitation,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().masked("email", invitation.email().address());
    let changes = match invitation.role() {
        Some(role) => changes.value("role", role.as_str()),
        None => changes.value("kind", "own_account"),
    };
    AuditEntry::new(actor, action, "invitation", invitation.id(), changes)
        .into_event(invitation.workspace_id())
}

async fn send_invitation(
    email_gateway: &dyn EmailGateway,
    web_url: &str,
    support_email: Option<&Email>,
    workspace: &Workspace,
    invitation: &Invitation,
    token: &InvitationToken,
) -> Result<(), UseCaseError> {
    let link = format!("{web_url}/convite#token={}", token.as_str());
    let (subject, text) = match invitation.role() {
        Some(role) => (
            "Você recebeu um convite no Imobflix",
            invitation_to_join(workspace.name(), role, &link),
        ),
        None => (
            "Convite para criar sua conta no Imobflix",
            invitation_to_create_an_account(&link),
        ),
    };
    email_gateway
        .send(&EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to: invitation.email().address().to_string(),
            subject: subject.into(),
            text: text + &questions_to(support_email),
        })
        .await
}

fn invitation_to_join(name: &str, role: Role, link: &str) -> String {
    let role = match role {
        Role::Owner => "Titular",
        Role::Admin => "Administrador",
        Role::Broker => "Corretor",
        Role::Finance => "Financeiro",
        Role::Assistant => "Assistente",
    };
    format!(
        "Você recebeu um convite para participar da conta \"{name}\" no Imobflix, no papel de {role}.\n\n\
         O Imobflix é um sistema para corretores e imobiliárias cuidarem de clientes, negócios e finanças.\n\n\
         Para ver o convite e escolher se aceita, abra o link:\n{link}\n\n\
         Entre ou faça seu cadastro com este mesmo e-mail. O convite vale por 7 dias. \
         Se recebeu mais de um, use o mais recente.\n\n\
         Se você não conhece esta conta, ignore este e-mail: nada acontece sem o seu aceite. \
         O Imobflix nunca pede sua senha ou código por e-mail.\n"
    )
}

// Neither the name of the account that invited nor a role: the person does not join it.
fn invitation_to_create_an_account(link: &str) -> String {
    format!(
        "Alguém que já usa o Imobflix convidou você para criar a sua própria conta.\n\n\
         O Imobflix é um sistema para corretores e imobiliárias cuidarem de clientes, negócios e finanças.\n\n\
         Para começar, abra o link:\n{link}\n\n\
         Faça seu cadastro com este mesmo e-mail. O convite vale por 7 dias. \
         Se recebeu mais de um, use o mais recente.\n\n\
         A conta é só sua: quem convidou não vê o que você cadastra, e você não vê nada da conta de quem convidou.\n\n\
         Por privacidade, este e-mail não diz quem convidou. Se ninguém falou com você sobre isso, \
         ignore: nada acontece sem o seu cadastro. \
         O Imobflix nunca pede sua senha ou código por e-mail.\n"
    )
}
