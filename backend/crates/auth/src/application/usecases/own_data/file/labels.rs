use shared_kernel::Channel;

use crate::enterprise::entities::PersonEventKind;
use crate::enterprise::value_objects::{
    AccountType, ContactChannel, CreciStatus, CreciType, PixKeyType, Role, WorkspaceKind,
};

/// The code that goes to the JSON and the words that go to the page.
type Label = (&'static str, &'static str);

pub fn role(role: Role) -> Label {
    let shown = match role {
        Role::Owner => "Titular",
        Role::Admin => "Administrador",
        Role::Broker => "Corretor",
        Role::Finance => "Financeiro",
        Role::Assistant => "Assistente",
    };
    (role.as_str(), shown)
}

pub fn account_kind(kind: WorkspaceKind) -> Label {
    let shown = match kind {
        WorkspaceKind::Individual => "Conta individual",
        WorkspaceKind::Agency => "Imobiliária",
    };
    (kind.as_str(), shown)
}

pub fn creci_type(creci_type: CreciType) -> Label {
    let shown = match creci_type {
        CreciType::Individual => "Pessoa física",
        CreciType::Company => "Pessoa jurídica",
        CreciType::Secondary => "Secundária",
        CreciType::Intern => "Estagiário",
    };
    (creci_type.as_str(), shown)
}

pub fn creci_status(status: CreciStatus) -> Label {
    let shown = match status {
        CreciStatus::Active => "Ativo",
        CreciStatus::Suspended => "Suspenso",
        CreciStatus::Cancelled => "Cancelado",
    };
    (status.as_str(), shown)
}

pub fn account_type(account_type: AccountType) -> Label {
    let shown = match account_type {
        AccountType::Checking => "Conta corrente",
        AccountType::Savings => "Conta poupança",
    };
    (account_type.as_str(), shown)
}

pub fn pix_key_type(key_type: PixKeyType) -> Label {
    let shown = match key_type {
        PixKeyType::Cpf => "CPF",
        PixKeyType::Cnpj => "CNPJ",
        PixKeyType::Email => "E-mail",
        PixKeyType::Phone => "Celular",
        PixKeyType::Random => "Chave aleatória",
    };
    (key_type.as_str(), shown)
}

pub fn channel(channel: ContactChannel) -> Label {
    let shown = match channel {
        ContactChannel::Email => "E-mail",
        ContactChannel::Phone => "Celular",
    };
    (channel.as_str(), shown)
}

pub fn origin(channel: Channel) -> Label {
    let shown = match channel {
        Channel::System => "Sistema",
        _ => "Site",
    };
    (channel.as_str(), shown)
}

pub fn event(kind: PersonEventKind) -> Label {
    let shown = match kind {
        PersonEventKind::SessionStarted => "Entrada no Imobflix",
        PersonEventKind::SessionEnded => "Sessão encerrada",
        PersonEventKind::AllSessionsEnded => "Todas as sessões encerradas",
        PersonEventKind::SessionEndedTokenReused => "Sessão encerrada por segurança",
        PersonEventKind::PasswordChanged => "Senha alterada",
        PersonEventKind::PasswordRecovered => "Senha redefinida pelo link de recuperação",
        PersonEventKind::TwoFactorEnabled => "Verificação em duas etapas ativada",
        PersonEventKind::TwoFactorDisabled => "Verificação em duas etapas desativada",
        PersonEventKind::RecoveryCodeUsed => "Código de recuperação usado",
        PersonEventKind::EmailChanged => "E-mail alterado",
        PersonEventKind::PhoneChanged => "Celular alterado",
        PersonEventKind::ProfileChanged => "Perfil alterado",
        PersonEventKind::BankDetailsChanged => "Dados bancários ou Pix alterados",
        PersonEventKind::ProfileRevealed => "Dado protegido do perfil exibido",
        PersonEventKind::MarketingConsentGranted => "Novidades e ofertas autorizadas",
        PersonEventKind::MarketingConsentWithdrawn => "Autorização de novidades e ofertas retirada",
        PersonEventKind::DataDownloaded => "Cópia dos seus dados baixada",
    };
    (kind.as_str(), shown)
}
