use shared_kernel::Channel;

use crate::enterprise::entities::PersonEventKind;
use crate::enterprise::value_objects::{
    AccountType, ContactChannel, CreciCheckDecision, CreciCheckEventKind, CreciCheckReason,
    CreciCheckSource, CreciStatus, CreciType, PixKeyType, Role, WorkspaceKind,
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

pub fn creci_check_decision(decision: CreciCheckDecision) -> Label {
    let shown = match decision {
        CreciCheckDecision::Approved => "Conferido",
        CreciCheckDecision::Refused => "Não conferido",
        CreciCheckDecision::Suspended => "Conferência suspensa",
    };
    (decision.as_str(), shown)
}

pub fn creci_check_reason(reason: CreciCheckReason) -> Label {
    let shown = match reason {
        CreciCheckReason::CardUnreadable => {
            "Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo."
        }
        CreciCheckReason::RegistrationDiffers => {
            "O número, o estado ou o tipo não são os que aparecem na carteira ou no conselho."
        }
        CreciCheckReason::NameDiffers => {
            "O nome do perfil não é o que aparece na carteira ou no conselho."
        }
        CreciCheckReason::NotFound => "Não encontramos esta inscrição na consulta do conselho.",
        CreciCheckReason::NotActive => "O conselho não mostra esta inscrição como ativa.",
        CreciCheckReason::Reported => "Recebemos um aviso e precisamos conferir a sua inscrição.",
        CreciCheckReason::Other => "Outro motivo",
    };
    (reason.as_str(), shown)
}

pub fn creci_check_source(source: CreciCheckSource) -> Label {
    let shown = match source {
        CreciCheckSource::Search => "Consulta no site do conselho",
        CreciCheckSource::Certificate => "Certidão de regularidade",
        CreciCheckSource::Contact => "Contato com o conselho",
    };
    (source.as_str(), shown)
}

pub fn creci_check_event(kind: CreciCheckEventKind) -> Label {
    let shown = match kind {
        CreciCheckEventKind::Asked => "Você pediu a conferência",
        CreciCheckEventKind::CardOpened | CreciCheckEventKind::CardShown => {
            "A equipe do Imobflix abriu a foto da sua carteira"
        }
        CreciCheckEventKind::Approved => "Conferido",
        CreciCheckEventKind::Refused => "Não conferido",
        CreciCheckEventKind::Suspended => "Conferência suspensa",
    };
    (kind.as_str(), shown)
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
        PersonEventKind::MorningEmailTurnedOn => "E-mail da manhã ligado",
        PersonEventKind::MorningEmailTurnedOff => "E-mail da manhã desligado",
    };
    (kind.as_str(), shown)
}
