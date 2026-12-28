mod labels;
mod page;

use std::io::{Cursor, Write};

use serde_json::{Map, Value, json};
use shared_kernel::{Document, UseCaseError, clock};
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use self::labels::{account_kind, account_type, channel, creci_status, creci_type, event, role};
use crate::enterprise::entities::{
    LeftAccount, OwnAccount, OwnContactChange, OwnCreciCheck, OwnCreciCheckEvent, OwnDashboard,
    OwnData, OwnField, OwnRegistration, OwnRuleAcceptance, OwnSection, OwnSession, OwnValue,
    PersonEvent, Profile, TermsAcceptance,
};

pub enum StoredImage {
    NotSent,
    Missing,
    Found { key: String, bytes: Vec<u8> },
}

pub struct Images {
    pub photo: StoredImage,
    pub creci_card: StoredImage,
}

/// Above the headers the format writes for each file, so that the buffer never grows and is copied.
const ENTRY_OVERHEAD: usize = 256;

struct Field {
    key: &'static str,
    label: &'static str,
    value: Value,
    shown: Option<String>,
}

enum Content {
    One(Vec<Field>),
    Many(Vec<Vec<Field>>),
}

struct Section {
    key: &'static str,
    title: &'static str,
    content: Content,
}

/// The page and the JSON come from the same sections, so they always hold the same data.
pub fn build(
    data: &OwnData,
    profile: &Profile,
    images: Images,
    current_session: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<u8>, UseCaseError> {
    let photo = named("foto", &images.photo);
    let card = named("carteira-creci", &images.creci_card);
    let sections = sections(data, profile, &photo, &card, current_session)?;
    let page = page::render(&sections, now);
    let json = serde_json::to_vec_pretty(&as_json(&sections, now)?)
        .map_err(|error| UseCaseError::Internal(error.to_string()))?;

    let mut files = vec![
        ("meus-dados.html".to_string(), page.into_bytes()),
        ("dados.json".to_string(), json),
    ];
    for (image, (name, _)) in [(images.photo, photo), (images.creci_card, card)] {
        if let (StoredImage::Found { bytes, .. }, Some(name)) = (image, name) {
            files.push((name, bytes));
        }
    }
    archive(files).map_err(|error| UseCaseError::Internal(error.to_string()))
}

pub fn archive(files: Vec<(String, Vec<u8>)>) -> zip::result::ZipResult<Vec<u8>> {
    let size = files
        .iter()
        .map(|(name, bytes)| bytes.len() + 2 * name.len() + ENTRY_OVERHEAD);
    let mut writer = ZipWriter::new(Cursor::new(Vec::with_capacity(size.sum())));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in files {
        writer.start_file(name, options)?;
        writer.write_all(&bytes)?;
    }
    Ok(writer.finish()?.into_inner())
}

fn named(name: &str, image: &StoredImage) -> (Option<String>, &'static str) {
    match image {
        StoredImage::NotSent => (None, "Não enviada"),
        StoredImage::Missing => (None, "Não encontrada"),
        StoredImage::Found { key, .. } => {
            let extension = key
                .rsplit_once('.')
                .map(|(_, extension)| extension)
                .filter(|extension| extension.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .unwrap_or("bin");
            (Some(format!("{name}.{extension}")), "")
        }
    }
}

fn as_json(sections: &[Section], now: OffsetDateTime) -> Result<Value, UseCaseError> {
    let object = |fields: &[Field]| -> Value {
        fields
            .iter()
            .map(|field| (field.key.to_string(), field.value.clone()))
            .collect::<Map<_, _>>()
            .into()
    };
    let mut file = Map::from_iter([("generated_at".to_string(), json!(rfc3339(now)?))]);
    for section in sections {
        let content = match &section.content {
            Content::One(fields) => object(fields),
            Content::Many(records) => records.iter().map(|fields| object(fields)).collect(),
        };
        file.insert(section.key.to_string(), content);
    }
    Ok(file.into())
}

fn rfc3339(at: OffsetDateTime) -> Result<String, UseCaseError> {
    at.format(&Rfc3339)
        .map_err(|error| UseCaseError::Internal(error.to_string()))
}

fn text(key: &'static str, label: &'static str, value: Option<&str>) -> Field {
    Field {
        key,
        label,
        value: json!(value),
        shown: value.map(str::to_string),
    }
}

fn coded(
    key: &'static str,
    label: &'static str,
    value: Option<(&'static str, &'static str)>,
) -> Field {
    Field {
        key,
        label,
        value: json!(value.map(|(code, _)| code)),
        shown: value.map(|(_, shown)| shown.to_string()),
    }
}

fn list(key: &'static str, label: &'static str, values: &[String]) -> Field {
    Field {
        key,
        label,
        value: json!(values),
        shown: (!values.is_empty()).then(|| values.join(", ")),
    }
}

fn yes_no(key: &'static str, label: &'static str, value: bool) -> Field {
    Field {
        key,
        label,
        value: json!(value),
        shown: Some(if value { "Sim" } else { "Não" }.into()),
    }
}

fn number(key: &'static str, label: &'static str, value: i16) -> Field {
    Field {
        key,
        label,
        value: json!(value),
        shown: Some(value.to_string()),
    }
}

fn moment(
    key: &'static str,
    label: &'static str,
    at: Option<OffsetDateTime>,
) -> Result<Field, UseCaseError> {
    Ok(Field {
        key,
        label,
        value: json!(at.map(rfc3339).transpose()?),
        shown: at.map(clock::written_business_time),
    })
}

fn day(key: &'static str, label: &'static str, on: Option<Date>) -> Field {
    Field {
        key,
        label,
        value: json!(on.map(|on| on.to_string())),
        shown: on.map(|on| format!("{:02}/{:02}/{}", on.day(), u8::from(on.month()), on.year())),
    }
}

fn document(document: Option<&Document>) -> [Field; 2] {
    [
        Field {
            key: "document_type",
            label: "Tipo de documento",
            value: json!(document.map(|document| document.document_type().as_str())),
            shown: document.map(|document| document.document_type().as_str().to_uppercase()),
        },
        text(
            "document",
            "CPF ou CNPJ",
            document.map(|document| document.number()),
        ),
    ]
}

fn image(
    key: &'static str,
    label: &'static str,
    (name, absent): &(Option<String>, &'static str),
) -> Field {
    Field {
        key,
        label,
        value: json!(name),
        shown: Some(name.as_ref().map_or_else(
            || absent.to_string(),
            |name| format!("No arquivo {name}, nesta pasta"),
        )),
    }
}

type NamedImage = (Option<String>, &'static str);
type Record = Result<Vec<Field>, UseCaseError>;

fn sections(
    data: &OwnData,
    profile: &Profile,
    photo: &NamedImage,
    card: &NamedImage,
    current_session: Uuid,
) -> Result<Vec<Section>, UseCaseError> {
    fn many<T>(
        key: &'static str,
        title: &'static str,
        items: &[T],
        record: impl Fn(&T) -> Record,
    ) -> Result<Section, UseCaseError> {
        Ok(Section {
            key,
            title,
            content: Content::Many(items.iter().map(record).collect::<Result<_, _>>()?),
        })
    }
    let one = |key, title, fields| Section {
        key,
        title,
        content: Content::One(fields),
    };
    let mut sections = vec![
        one(
            "registration",
            "Cadastro",
            registration(&data.registration)?,
        ),
        one("profile", "Perfil", profile_fields(profile, photo, card)),
        one(
            "bank_details",
            "Dados bancários e Pix",
            bank_details(profile),
        ),
        many(
            "accounts",
            "Contas de que você participa",
            &data.accounts,
            account,
        )?,
        many(
            "left_accounts",
            "Contas de que você saiu",
            &data.left_accounts,
            left_account,
        )?,
        many(
            "terms_acceptances",
            "Aceites dos Termos de uso e da Política de privacidade",
            &data.terms_acceptances,
            terms_acceptance,
        )?,
        many(
            "dashboards",
            "Painéis que você montou",
            &data.dashboards,
            dashboard,
        )?,
        many(
            "rule_acceptances",
            "Aceites da regra da imobiliária",
            &data.rule_acceptances,
            rule_acceptance,
        )?,
        one(
            "marketing_consent",
            "Autorização de novidades e ofertas",
            marketing_consent(&data.registration)?,
        ),
        many(
            "contact_changes",
            "Trocas de e-mail ou celular em andamento",
            &data.contact_changes,
            contact_change,
        )?,
        many("sessions", "Sessões ativas", &data.sessions, |own| {
            session(own, current_session)
        })?,
        many(
            "security_events",
            "Atividade de segurança",
            &data.events,
            security_event,
        )?,
    ];
    if let Some(is_on) = data.morning_email {
        let fields = vec![yes_no("enabled", "Ligado", is_on)];
        sections.push(one("morning_email", "E-mail da manhã", fields));
    }
    if let Some(check) = &data.creci_check {
        sections.push(one(
            "creci_check",
            "Conferência do CRECI",
            creci_check(check)?,
        ));
        sections.push(many(
            "creci_check_events",
            "Histórico da conferência do CRECI",
            &check.events,
            creci_check_event,
        )?);
    }
    for of_other in &data.of_other_modules {
        sections.push(section_of_another_module(of_other)?);
    }
    Ok(sections)
}

fn section_of_another_module(section: &OwnSection) -> Result<Section, UseCaseError> {
    let record =
        |fields: &Vec<OwnField>| -> Record { fields.iter().map(field_of_another_module).collect() };
    let records = section.records.iter().map(record);
    Ok(Section {
        key: section.key,
        title: section.title,
        content: Content::Many(records.collect::<Result<_, _>>()?),
    })
}

fn field_of_another_module(field: &OwnField) -> Result<Field, UseCaseError> {
    let (key, label) = (field.key, field.label);
    Ok(match &field.value {
        OwnValue::Text(value) => text(key, label, value.as_deref()),
        OwnValue::Moment(at) => moment(key, label, *at)?,
        OwnValue::Coded(value) => coded(key, label, *value),
        OwnValue::Days(days) => Field {
            key,
            label,
            value: json!(days.iter().map(Date::to_string).collect::<Vec<_>>()),
            shown: (!days.is_empty()).then(|| {
                let written = days.iter().map(|day| {
                    let month = u8::from(day.month());
                    format!("{:02}/{month:02}/{}", day.day(), day.year())
                });
                written.collect::<Vec<_>>().join(", ")
            }),
        },
    })
}

fn registration(user: &OwnRegistration) -> Record {
    Ok(vec![
        text("name", "Nome", Some(&user.name)),
        text("email", "E-mail", Some(&user.email)),
        moment(
            "email_verified_at",
            "E-mail confirmado em",
            user.email_verified_at,
        )?,
        text("phone", "Celular", Some(&user.phone)),
        moment(
            "phone_verified_at",
            "Celular confirmado em",
            user.phone_verified_at,
        )?,
        moment("created_at", "Cadastro feito em", Some(user.created_at))?,
    ])
}

fn marketing_consent(user: &OwnRegistration) -> Record {
    let consent = user.marketing_consent.as_ref();
    Ok(vec![
        yes_no(
            "granted",
            "Autorizada",
            consent.is_some() && user.marketing_revoked_at.is_none(),
        ),
        text(
            "version",
            "Versão do texto",
            consent.map(|consent| consent.version.as_str()),
        ),
        moment(
            "consented_at",
            "Autorizada em",
            consent.map(|consent| consent.granted_at),
        )?,
        moment("revoked_at", "Retirada em", user.marketing_revoked_at)?,
    ])
}

fn profile_fields(profile: &Profile, photo: &NamedImage, card: &NamedImage) -> Vec<Field> {
    let identification = profile.identification();
    let creci = profile.creci();
    let contact = profile.contact();
    let area = profile.service_area();
    let presentation = profile.presentation();
    let networks = contact
        .social_links
        .iter()
        .map(|link| format!("{}: {}", link.network, link.address))
        .collect::<Vec<_>>();

    let mut fields = vec![
        text(
            "full_name",
            "Nome completo",
            identification.full_name.as_deref(),
        ),
        text(
            "professional_name",
            "Nome profissional",
            identification.professional_name.as_deref(),
        ),
    ];
    fields.extend(document(identification.document.as_ref()));
    fields.extend([
        image("photo", "Foto", photo),
        text("creci_number", "Número do CRECI", creci.number.as_deref()),
        text("creci_state", "Estado do CRECI", creci.state.as_deref()),
        coded(
            "creci_type",
            "Tipo do CRECI",
            creci.creci_type.map(creci_type),
        ),
        coded(
            "creci_status",
            "Situação do CRECI",
            creci.status.map(creci_status),
        ),
        text("creci_agency", "Imobiliária", creci.agency.as_deref()),
        text("creci_position", "Cargo", creci.position.as_deref()),
        image("creci_card", "Carteira do CRECI", card),
        text("zip_code", "CEP", contact.zip_code.as_deref()),
        text("street", "Rua", contact.street.as_deref()),
        text("street_number", "Número", contact.number.as_deref()),
        text("complement", "Complemento", contact.complement.as_deref()),
        text("district", "Bairro", contact.district.as_deref()),
        text("city", "Cidade", contact.city.as_deref()),
        text("state", "Estado", contact.state.as_deref()),
        list("phones", "Telefones", &contact.phones),
        text("website", "Site", contact.website.as_deref()),
        list("social_links", "Redes sociais", &networks),
        list("cities", "Cidades atendidas", &area.cities),
        list("neighborhoods", "Bairros atendidos", &area.neighborhoods),
        list("specialties", "Especialidades", &area.specialties),
        text(
            "presentation",
            "Apresentação",
            presentation.presentation.as_deref(),
        ),
        list("languages", "Idiomas", &presentation.languages),
        text(
            "experience",
            "Experiência",
            presentation.experience.as_deref(),
        ),
    ]);
    fields
}

fn bank_details(profile: &Profile) -> Vec<Field> {
    let bank = profile.bank_details();
    let pix = bank.pix_key.as_ref();
    vec![
        text("bank_name", "Banco", bank.bank_name.as_deref()),
        text("bank_branch", "Agência", bank.branch.as_deref()),
        text("bank_account", "Conta", bank.account.as_deref()),
        coded(
            "bank_account_type",
            "Tipo de conta",
            bank.account_type.map(account_type),
        ),
        coded(
            "pix_key_type",
            "Tipo da chave Pix",
            pix.map(|key| labels::pix_key_type(key.key_type())),
        ),
        text("pix_key", "Chave Pix", pix.map(|key| key.value())),
    ]
}

fn account(account: &OwnAccount) -> Record {
    let mut fields = vec![
        text("name", "Conta", Some(&account.name)),
        coded("kind", "Tipo", Some(account_kind(account.kind))),
        coded("role", "Papel", Some(role(account.role))),
        yes_no(
            "finance_granted",
            "Acesso extra ao Financeiro",
            account.finance_granted,
        ),
        moment("joined_at", "Entrada em", Some(account.joined_at))?,
    ];
    if account.holder_document.is_some() {
        fields.extend(document(account.holder_document.as_ref()));
    }
    Ok(fields)
}

fn left_account(account: &LeftAccount) -> Record {
    Ok(vec![
        text("name", "Conta", Some(&account.name)),
        moment("joined_at", "Entrada em", Some(account.joined_at))?,
        moment("left_at", "Saída em", Some(account.left_at))?,
    ])
}

fn dashboard(dashboard: &OwnDashboard) -> Record {
    Ok(vec![
        text("account", "Conta", Some(&dashboard.account_name)),
        text("name", "Painel", Some(&dashboard.name)),
        list("cards", "Cartões e fórmulas", &dashboard.cards),
        moment("created_at", "Criado em", Some(dashboard.created_at))?,
        moment("updated_at", "Mudado em", Some(dashboard.updated_at))?,
    ])
}

fn terms_acceptance(accepted: &TermsAcceptance) -> Record {
    Ok(vec![
        text("version", "Versão", Some(&accepted.version)),
        moment("accepted_at", "Aceita em", Some(accepted.accepted_at))?,
    ])
}

fn rule_acceptance(accepted: &OwnRuleAcceptance) -> Record {
    Ok(vec![
        text("agency_name", "Imobiliária", Some(&accepted.agency_name)),
        number("text_version", "Versão do texto", accepted.text_version),
        number("hold_days", "Prazo em dias", accepted.hold_days),
        moment("accepted_at", "Aceita em", Some(accepted.accepted_at))?,
    ])
}

fn contact_change(change: &OwnContactChange) -> Record {
    Ok(vec![
        coded("channel", "Troca de", Some(channel(change.channel))),
        text("address", "Novo endereço ou número", Some(&change.address)),
        moment("created_at", "Pedida em", Some(change.created_at))?,
    ])
}

fn session(own: &OwnSession, current: Uuid) -> Record {
    let session = &own.session;
    Ok(vec![
        text("device", "Aparelho", session.device().name.as_deref()),
        yes_no("mobile", "Celular ou tablet", session.device().mobile),
        moment("started_at", "Entrada em", Some(own.started_at))?,
        moment(
            "last_used_at",
            "Último uso em",
            Some(session.last_used_at()),
        )?,
        yes_no(
            "gets_reminders",
            "Recebe avisos com o Imobflix fechado",
            own.gets_reminders,
        ),
        yes_no("current", "Sessão deste download", session.id() == current),
    ])
}

fn security_event(happened: &PersonEvent) -> Record {
    Ok(vec![
        coded("event", "O que aconteceu", Some(event(happened.kind))),
        coded("channel", "Origem", Some(labels::origin(happened.channel))),
        moment("occurred_at", "Quando", Some(happened.occurred_at))?,
    ])
}

fn creci_check(check: &OwnCreciCheck) -> Record {
    let mut fields = vec![
        text("full_name", "Nome completo", Some(&check.full_name)),
        text(
            "professional_name",
            "Nome profissional",
            Some(&check.professional_name),
        ),
    ];
    fields.extend(document(Some(&check.document)));
    fields.extend([
        text("creci_number", "Número do CRECI", Some(&check.creci_number)),
        text("creci_state", "Estado do CRECI", Some(&check.creci_state)),
        coded(
            "creci_type",
            "Tipo do CRECI",
            Some(creci_type(check.creci_type)),
        ),
        moment("asked_at", "Pedida em", check.asked_at)?,
        coded(
            "decision",
            "Resultado",
            check.decision.map(labels::creci_check_decision),
        ),
        coded(
            "reason",
            "Motivo",
            check.reason.map(labels::creci_check_reason),
        ),
        text("message", "Explicação", check.message.as_deref()),
        coded(
            "source",
            "Onde foi conferido",
            check.source.map(labels::creci_check_source),
        ),
        moment("decided_at", "Decidida em", check.decided_at)?,
        day(
            "check_again_on",
            "Conferir de novo em",
            check.check_again_on,
        ),
        moment("barred_at", "Fora do ar desde", check.barred_at)?,
    ]);
    Ok(fields)
}

fn creci_check_event(happened: &OwnCreciCheckEvent) -> Record {
    Ok(vec![
        coded(
            "event",
            "O que aconteceu",
            Some(labels::creci_check_event(happened.kind)),
        ),
        text(
            "creci_number",
            "Número do CRECI",
            Some(&happened.creci_number),
        ),
        text(
            "creci_state",
            "Estado do CRECI",
            Some(&happened.creci_state),
        ),
        coded(
            "reason",
            "Motivo",
            happened.reason.map(labels::creci_check_reason),
        ),
        text("message", "Explicação", happened.message.as_deref()),
        coded(
            "source",
            "Onde foi conferido",
            happened.source.map(labels::creci_check_source),
        ),
        moment("occurred_at", "Quando", Some(happened.occurred_at))?,
    ])
}

#[cfg(test)]
mod tests;
