//! The customers and the deals of an individual account, as sheets of the file that its holder downloads.
//! docs/product/account-export.md.

use std::collections::HashMap;

use shared_kernel::{Cell, DocumentType, Encryption, SheetPage, UseCaseError};
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::database::contacts;
use super::http::contact::dto::ending;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, FunnelKind, LeadSource, LegalBasis, LossReason, MaritalStatus,
    PropertyUse,
};

const ROWS: i64 = 500;
/// Whoever was being erased when the reading started may have the hour of a little before it.
const ERASURE_IN_PROGRESS: Duration = Duration::seconds(10);

const HAS_OPEN_ERASURE: &str = "(EXISTS (SELECT 1 FROM customers.erasure_requests asked \
     WHERE asked.workspace_id = contacts.workspace_id AND asked.contact_id = contacts.id AND asked.status = 'open') \
     OR EXISTS (SELECT 1 FROM customers.arrivals came \
     JOIN customers.contacts own ON own.workspace_id = came.workspace_id AND own.id = came.contact_id \
     JOIN customers.departure_packages left_as ON left_as.id = came.package_id \
     JOIN customers.departure_requests asked ON asked.departure_id = left_as.departure_id \
     AND asked.contact_id = left_as.contact_id AND asked.kind = 'erasure' AND asked.answer IS NULL \
     WHERE came.workspace_id = contacts.workspace_id AND contacts.id IN (own.id, own.merged_into_id)))";
const STAYS: &str = "contacts.deleted_at IS NULL AND contacts.anonymized_at IS NULL \
     AND contacts.merged_into_id IS NULL AND contacts.transferred_at IS NULL";

pub const CONTACT_COLUMNS: [&str; 25] = [
    "Nome",
    "Tipo",
    "WhatsApp",
    "E-mail",
    "Documento",
    "Número do documento (só o final)",
    "RG (só o final)",
    "Órgão emissor",
    "Nascimento",
    "Estado civil",
    "Profissão",
    "CEP",
    "Rua",
    "Número",
    "Complemento",
    "Bairro",
    "Cidade",
    "Estado",
    "Perfis",
    "Etiquetas",
    "Primeiro contato",
    "Origem",
    "Base legal",
    "Referência",
    "Observações",
];

pub const DEAL_COLUMNS: [&str; 20] = [
    "Funil",
    "Etapa",
    "Imóvel",
    "Empreendimento",
    "Planta",
    "Uso",
    "Tipo do imóvel",
    "Compradores ou inquilinos",
    "Vendedores ou proprietários",
    "Valor da venda ou do aluguel por mês (R$)",
    "Comissão (R$)",
    "Comissão (%)",
    "Criado em",
    "Prazo",
    "Fechado ou alugado em",
    "Perdido em",
    "Motivo da perda",
    "Referência",
    "Descrição",
    "Textos retirados",
];

pub async fn contact_sheet(
    pool: &PgPool,
    encryption: &Encryption,
    workspace_id: Uuid,
    after: Option<Uuid>,
) -> Result<SheetPage, UseCaseError> {
    let mut conn = pool.acquire().await?;
    let condition = format!("{STAYS} AND NOT {HAS_OPEN_ERASURE}");
    let after = after.unwrap_or_default();
    let found =
        contacts::list_after(&mut conn, encryption, workspace_id, after, ROWS, &condition).await?;
    let ids: Vec<Uuid> = found.iter().map(Contact::id).collect();
    let labels: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT cl.contact_id, string_agg(l.name, ', ' ORDER BY l.name) FROM customers.contact_labels cl \
         JOIN customers.labels l ON l.workspace_id = cl.workspace_id AND l.id = cl.label_id \
         WHERE cl.workspace_id = $1 AND cl.contact_id = ANY ($2) AND l.deleted_at IS NULL GROUP BY cl.contact_id",
    )
    .bind(workspace_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut labels: HashMap<Uuid, String> = labels.into_iter().collect();
    Ok(SheetPage {
        next: next(&ids),
        rows: found
            .iter()
            .map(|contact| contact_row(contact, labels.remove(&contact.id())))
            .collect(),
    })
}

fn next(ids: &[Uuid]) -> Option<Uuid> {
    let is_full = i64::try_from(ids.len()).is_ok_and(|rows| rows == ROWS);
    ids.last().copied().filter(|_| is_full)
}

fn contact_row(contact: &Contact, labels: Option<String>) -> Vec<Cell> {
    let data = contact.data();
    let address = &data.address;
    let document = data.document.as_ref();
    let profiles: Vec<&str> = data.profiles.iter().copied().map(profile).collect();
    vec![
        data.name.as_str().into(),
        contact_type(data.contact_type).into(),
        phone(data.whatsapp.as_e164()).into(),
        data.email.as_ref().map(|email| email.address()).into(),
        document
            .map(|document| match document.document_type() {
                DocumentType::Cpf => "CPF",
                DocumentType::Cnpj => "CNPJ",
            })
            .into(),
        document.map(|document| masked(document.number())).into(),
        data.rg.as_ref().map(|rg| masked(rg.number())).into(),
        data.rg_issuer.clone().into(),
        data.birth_date.into(),
        data.marital_status.map(marital_status).into(),
        data.profession.clone().into(),
        address.zip_code.as_deref().map(zip_code).into(),
        address.street.clone().into(),
        address.number.clone().into(),
        address.complement.clone().into(),
        address.district.clone().into(),
        address.city.clone().into(),
        address.state.clone().into(),
        profiles.join(", ").into(),
        labels.into(),
        data.first_contact_on.into(),
        data.source.map(source).into(),
        legal_basis(data.legal_basis).into(),
        data.external_reference.clone().into(),
        data.notes.clone().into(),
    ]
}

#[derive(sqlx::FromRow)]
struct DealRow {
    id: Uuid,
    funnel: String,
    stage: String,
    property_title: Option<String>,
    development: Option<String>,
    floor_plan: Option<String>,
    property_use: Option<String>,
    property_type: Option<String>,
    buyers: Option<String>,
    sellers: Option<String>,
    value_cents: Option<i64>,
    fee_cents: Option<i64>,
    fee_percentage: Option<String>,
    created_on: Date,
    due_on: Option<Date>,
    closed_on: Option<Date>,
    lost_on: Option<Date>,
    loss_reason: Option<String>,
    external_reference: Option<String>,
    description: Option<String>,
    hides_somebody: bool,
}

pub async fn deal_sheet(
    pool: &PgPool,
    workspace_id: Uuid,
    after: Option<Uuid>,
) -> Result<SheetPage, UseCaseError> {
    let sql = format!(
        "SELECT d.id, s.funnel, s.name AS stage, d.property_title, d.development, d.floor_plan, d.property_use, \
         d.property_type, people.buyers, people.sellers, d.value_cents, d.fee_cents, \
         replace(trim_scale(d.fee_percentage)::text, '.', ',') AS fee_percentage, \
         (d.created_at AT TIME ZONE 'America/Sao_Paulo')::date AS created_on, d.due_on, d.closed_on, d.lost_on, \
         d.loss_reason, d.external_reference, d.description, coalesce(people.hides_somebody, false) AS hides_somebody \
         FROM customers.deals d \
         JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
         CROSS JOIN LATERAL (\
         SELECT string_agg(shown.name, ', ' ORDER BY shown.position) FILTER (WHERE shown.role <> 'seller') AS buyers, \
         string_agg(shown.name, ', ' ORDER BY shown.position) FILTER (WHERE shown.role = 'seller') AS sellers, \
         bool_or(NOT shown.goes) AS hides_somebody \
         FROM (SELECT p.role, p.position, who.goes, \
         CASE WHEN who.goes THEN contacts.name ELSE 'Cliente fora do arquivo' END AS name \
         FROM customers.deal_parties p \
         JOIN customers.contacts ON contacts.workspace_id = p.workspace_id AND contacts.id = p.contact_id \
         CROSS JOIN LATERAL (SELECT {STAYS} AND NOT {HAS_OPEN_ERASURE} AS goes) who \
         WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id) shown) people \
         WHERE d.workspace_id = $1 AND d.id > $2 AND d.deleted_at IS NULL AND d.transferred_at IS NULL \
         ORDER BY d.id LIMIT $3"
    );
    let found: Vec<DealRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(after.unwrap_or_default())
        .bind(ROWS)
        .fetch_all(pool)
        .await?;
    let ids: Vec<Uuid> = found.iter().map(|deal| deal.id).collect();
    Ok(SheetPage {
        next: next(&ids),
        rows: found.into_iter().map(deal_row).collect(),
    })
}

fn deal_row(mut deal: DealRow) -> Vec<Cell> {
    let its_funnel = FunnelKind::parse(&deal.funnel);
    let use_of_it = deal.property_use.as_deref().and_then(PropertyUse::parse);
    let reason = deal.loss_reason.as_deref().and_then(LossReason::parse);
    // What somebody typed may say who the customer left out is.
    let mut is_withdrawn = false;
    if deal.hides_somebody {
        for typed in [
            &mut deal.property_title,
            &mut deal.external_reference,
            &mut deal.description,
        ] {
            is_withdrawn |= typed.take().is_some();
        }
    }
    vec![
        its_funnel.map(funnel).into(),
        deal.stage.into(),
        deal.property_title.into(),
        deal.development.into(),
        deal.floor_plan.into(),
        use_of_it.map(property_use).into(),
        deal.property_type.into(),
        deal.buyers.into(),
        deal.sellers.into(),
        deal.value_cents.map(Cell::Cents).unwrap_or(Cell::Empty),
        deal.fee_cents.map(Cell::Cents).unwrap_or(Cell::Empty),
        deal.fee_percentage.into(),
        deal.created_on.into(),
        deal.due_on.into(),
        deal.closed_on.into(),
        deal.lost_on.into(),
        reason.map(|reason| loss_reason(reason, its_funnel)).into(),
        deal.external_reference.into(),
        deal.description.into(),
        is_withdrawn.then_some("Sim").into(),
    ]
}

/// How many customers only a request to erase keeps out.
pub async fn contacts_left_out(pool: &PgPool, workspace_id: Uuid) -> Result<i64, UseCaseError> {
    let sql = format!(
        "SELECT count(*) FROM customers.contacts WHERE contacts.workspace_id = $1 AND {STAYS} AND {HAS_OPEN_ERASURE}"
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .fetch_one(pool)
        .await?)
}

/// Whether a file that started to be read at `since` may have somebody who was erased, or asked to be, afterwards.
pub async fn somebody_left_since(
    pool: &PgPool,
    workspace_id: Uuid,
    since: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.contacts WHERE workspace_id = $1 AND anonymized_at >= $2) \
         OR EXISTS (SELECT 1 FROM customers.erasure_requests \
         WHERE workspace_id = $1 AND status = 'open' AND created_at >= $2) \
         OR EXISTS (SELECT 1 FROM customers.arrivals came \
         JOIN customers.departure_packages left_as ON left_as.id = came.package_id \
         JOIN customers.departure_requests asked ON asked.departure_id = left_as.departure_id \
         AND asked.contact_id = left_as.contact_id AND asked.kind = 'erasure' AND asked.answer IS NULL \
         WHERE came.workspace_id = $1 AND asked.created_at >= $2)",
    )
    .bind(workspace_id)
    .bind(since - ERASURE_IN_PROGRESS)
    .fetch_one(pool)
    .await?)
}

fn masked(number: &str) -> String {
    format!("•••{}", ending(number).unwrap_or_default())
}

/// A Brazilian one as people write it, which no spreadsheet takes for a formula. The others keep their code.
fn phone(e164: &str) -> String {
    let national = e164
        .strip_prefix("+55")
        .filter(|rest| rest.is_ascii() && matches!(rest.len(), 10 | 11));
    national.map_or_else(
        || e164.into(),
        |rest| {
            let (area, number) = rest.split_at(2);
            let (start, end) = number.split_at(number.len() - 4);
            format!("({area}) {start}-{end}")
        },
    )
}

/// With the hyphen, or a spreadsheet takes the zero of São Paulo away.
fn zip_code(digits: &str) -> String {
    match (digits.len(), digits.is_ascii()) {
        (8, true) => format!("{}-{}", &digits[..5], &digits[5..]),
        _ => digits.into(),
    }
}

fn contact_type(value: ContactType) -> &'static str {
    match value {
        ContactType::Person => "Pessoa",
        ContactType::Company => "Empresa",
    }
}

fn profile(value: ContactProfile) -> &'static str {
    match value {
        ContactProfile::Buyer => "Comprador",
        ContactProfile::Seller => "Vendedor",
        ContactProfile::Investor => "Investidor",
    }
}

fn marital_status(value: MaritalStatus) -> &'static str {
    match value {
        MaritalStatus::Single => "Solteiro(a)",
        MaritalStatus::Married => "Casado(a)",
        MaritalStatus::StableUnion => "União estável",
        MaritalStatus::Divorced => "Divorciado(a)",
        MaritalStatus::Separated => "Separado(a)",
        MaritalStatus::Widowed => "Viúvo(a)",
    }
}

fn source(value: LeadSource) -> &'static str {
    match value {
        LeadSource::Organic => "Orgânico",
        LeadSource::Ad => "Anúncio",
        LeadSource::Repurchase => "Recompra",
        LeadSource::Action => "Ação",
        LeadSource::AgencyList => "Lista da imobiliária",
        LeadSource::Capture => "Captação",
        LeadSource::Site => "Site",
        LeadSource::Other => "Outro",
    }
}

fn legal_basis(value: LegalBasis) -> &'static str {
    match value {
        LegalBasis::Consent => "Consentimento",
        LegalBasis::PreContract => "Procedimentos para contrato",
        LegalBasis::LegitimateInterest => "Interesse legítimo",
    }
}

fn property_use(value: PropertyUse) -> &'static str {
    match value {
        PropertyUse::Residential => "Residencial",
        PropertyUse::Commercial => "Comercial",
    }
}

fn funnel(value: FunnelKind) -> &'static str {
    match value {
        FunnelKind::Sale => "Venda",
        FunnelKind::Rent => "Aluguel",
    }
}

fn loss_reason(value: LossReason, of: Option<FunnelKind>) -> &'static str {
    match value {
        LossReason::Price => "Preço",
        LossReason::CreditDenied => "Crédito não aprovado",
        LossReason::BoughtElsewhere if of == Some(FunnelKind::Rent) => "Alugou com outra pessoa",
        LossReason::BoughtElsewhere => "Comprou com outra pessoa",
        LossReason::GaveUp => "Desistiu",
        LossReason::NoAnswer => "Sem resposta",
        LossReason::Other => "Outro",
    }
}

#[cfg(test)]
mod tests;
