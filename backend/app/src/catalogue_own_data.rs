use std::collections::HashMap;

use async_trait::async_trait;
use auth::{OwnField, OwnRecords, OwnSection, OwnValue};
use catalogue::{CatalogueContext, OwnRequest};
use properties::postgres_catalogue_desk_repository::offers_made_by;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// Criterion 39 of `docs/product/catalogue.md`. Also with the catalogue off: what was stored is of the person.
pub struct CatalogueOwnRecords(pub CatalogueContext);

#[async_trait]
impl OwnRecords for CatalogueOwnRecords {
    async fn of(&self, user_id: Uuid) -> Result<Vec<OwnSection>, UseCaseError> {
        let context = &self.0;
        // Not of an account that the person left, as the rest of the file.
        let accounts: HashMap<Uuid, String> = sqlx::query_as(
            "SELECT m.id, w.name FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.deleted_at IS NULL AND w.deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_all(&context.pool)
        .await?
        .into_iter()
        .collect();
        let members: Vec<Uuid> = accounts.keys().copied().collect();
        let own = catalogue::own_catalogue(context, &members).await?;
        let offers = offers_made_by(&context.pool, &members).await?;

        let account = |member_id: &Uuid| {
            let name = accounts.get(member_id).cloned();
            field("account", "Conta", OwnValue::Text(name))
        };
        let participations = own.participations.iter().map(|one| {
            vec![
                account(&one.member_id),
                text(
                    "partner_whatsapp",
                    "WhatsApp para parceiros",
                    &one.partner_whatsapp,
                ),
                text(
                    "rules_version",
                    "Versão das regras aceitas",
                    &one.rules_version.to_string(),
                ),
                field(
                    "rules_accepted_at",
                    "Regras aceitas em",
                    OwnValue::Moment(Some(one.rules_accepted_at)),
                ),
            ]
        });
        let offers = offers.iter().map(|offer| {
            let audience = match offer.audience.as_str() {
                "everyone" => ("everyone", "Todos os corretores do catálogo"),
                _ => ("chosen", "Só corretores escolhidos"),
            };
            vec![
                account(&offer.member_id),
                text("code", "Código do imóvel", &code(offer.code_number)),
                field("audience", "Quem vê", OwnValue::Coded(Some(audience))),
                field(
                    "offered_at",
                    "Oferecido em",
                    OwnValue::Moment(Some(offer.offered_at)),
                ),
            ]
        });
        let readings = own.readings.iter().map(|reading| {
            vec![
                account(&reading.member_id),
                text("offer", "Imóvel aberto", &reading.offer_id.to_string()),
                field(
                    "opened_at",
                    "Aberto em",
                    OwnValue::Moment(Some(reading.first_read_at)),
                ),
            ]
        });
        let requests = own.requests.iter().map(|request| {
            let mut fields = vec![account(&request.member_id)];
            fields.extend(of_request(request));
            fields
        });
        let sections = [
            (
                "catalogue_participation",
                "Catálogo entre corretores: sua participação",
                participations.collect::<Vec<_>>(),
            ),
            (
                "catalogue_offers",
                "Catálogo entre corretores: imóveis que você ofereceu",
                offers.collect(),
            ),
            (
                "catalogue_readings",
                "Catálogo entre corretores: imóveis que você abriu nos últimos 90 dias",
                readings.collect(),
            ),
            (
                "catalogue_requests",
                "Catálogo entre corretores: pedidos de endereço que você fez ou respondeu",
                requests.collect(),
            ),
        ];
        let filled = sections.into_iter().filter(|(_, _, all)| !all.is_empty());
        let filled = filled.map(|(key, title, records)| OwnSection {
            key,
            title,
            records,
        });
        Ok(filled.collect())
    }
}

fn field(key: &'static str, label: &'static str, value: OwnValue) -> OwnField {
    OwnField { key, label, value }
}

fn text(key: &'static str, label: &'static str, value: &str) -> OwnField {
    field(key, label, OwnValue::Text(Some(value.into())))
}

fn code(number: i32) -> String {
    format!("IM-{number:04}")
}

fn of_request(request: &OwnRequest) -> Vec<OwnField> {
    let (side, other) = match request.is_asker {
        true => (("asked", "Você pediu"), "Quem captou"),
        false => (("answered", "Você respondeu"), "Quem pediu"),
    };
    let until = request.released_until.into_iter().collect();
    let mut fields = vec![
        field("side", "Pedido", OwnValue::Coded(Some(side))),
        text("code", "Código do imóvel", &code(request.property_code)),
        field(
            "other_side",
            other,
            OwnValue::Text(request.other_side.clone()),
        ),
        field("reason", "Motivo", OwnValue::Coded(reason(request.reason))),
        field(
            "status",
            "Situação",
            OwnValue::Coded(status(request.status)),
        ),
        field(
            "asked_at",
            "Pedido em",
            OwnValue::Moment(Some(request.asked_at)),
        ),
        field(
            "answered_at",
            "Respondido em",
            OwnValue::Moment(request.answered_at),
        ),
        field("released_until", "Liberado até", OwnValue::Days(until)),
        field(
            "ended_at",
            "Terminou em",
            OwnValue::Moment(request.ended_at),
        ),
        field(
            "end_cause",
            "Por que terminou",
            OwnValue::Coded(request.end_cause.and_then(end_cause)),
        ),
        field(
            "opened_on",
            "Dias em que o endereço foi aberto",
            OwnValue::Days(request.opened_on.clone()),
        ),
    ];
    if !request.is_asker {
        let version = request.owner_agreed_version;
        fields.push(field(
            "asker_whatsapp",
            "WhatsApp de quem pediu",
            OwnValue::Text(request.asker_whatsapp.clone()),
        ));
        fields.push(field(
            "owner_agreed_version",
            "Versão do texto em que você confirmou que o proprietário concorda",
            OwnValue::Text(version.map(|version| version.to_string())),
        ));
    }
    fields
}

type Word = Option<(&'static str, &'static str)>;

/// The code and its words. `None` only for a word that the crate does not have.
fn word(code: &str, words: &[(&'static str, &'static str)]) -> Word {
    words.iter().find(|(known, _)| *known == code).copied()
}

fn reason(code: &str) -> Word {
    word(
        code,
        &[
            ("customer", "Tem um cliente interessado"),
            ("visit", "Quer marcar uma visita"),
            ("evaluation", "Quer conhecer o imóvel antes de oferecer"),
        ],
    )
}

fn status(code: &str) -> Word {
    word(
        code,
        &[
            ("open", "Aberto"),
            ("released", "Endereço liberado"),
            ("refused", "Não liberado"),
            ("withdrawn", "Retirado por quem pediu"),
            ("cancelled", "Terminou sem resposta"),
            ("ended", "Liberação encerrada"),
        ],
    )
}

fn end_cause(code: &str) -> Word {
    word(
        code,
        &[
            ("captor", "Encerrado por quem captou"),
            ("offer_closed", "O imóvel saiu do catálogo"),
            (
                "authorization_or_owner",
                "Mudou a autorização ou o proprietário",
            ),
            ("address", "Mudou o endereço"),
            ("audience", "Mudou quem vê o imóvel"),
            ("participation", "Uma das contas saiu do catálogo"),
            ("account_erased", "A conta de quem pediu foi apagada"),
            ("restore", "Uma cópia do sistema foi restaurada"),
            ("date", "O prazo acabou"),
        ],
    )
}
