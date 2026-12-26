use std::sync::Arc;

use shared_kernel::{Actor, Channel, Document, DocumentType, Storage, UseCaseError, clock};
use time::{Date, Duration};
use uuid::Uuid;

use crate::application::ports::{Limit, Limits, MemberDirectory, PasswordCheck};
use crate::application::repositories::traits::{
    CustomerRequest, CustomerRequestKey, CustomerRequestKind, CustomerRequestReply,
    DepartureRequestRepository, KeptByRental, NewCustomerRequest, SearchedNumber, ShownToErase,
};
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::value_objects::{
    WhatsApp,
    text::{self, TITLE},
};

const MAX_TEXT: usize = 500;

const SEARCHES_PER_PERSON: Limit = Limit {
    scope: "customers.departed_searches_per_user",
    max: 30,
    window: Duration::HOUR,
};

const REQUESTS_PER_PERSON: Limit = Limit {
    scope: "customers.departed_requests_per_user",
    max: 30,
    window: Duration::DAY,
};

pub struct FoundCustomer {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
    pub broker_name: Option<String>,
    pub left_on: Date,
}

pub struct RecordCustomerRequest {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
    pub kind: CustomerRequestKind,
    pub note: Option<String>,
    pub shown: ShownToErase,
    pub current_password: Option<String>,
    pub ip_subject: String,
}

pub struct AnswerCustomerRequest {
    pub user_id: Uuid,
    pub key: CustomerRequestKey,
    pub reply: CustomerRequestReply,
    pub current_password: Option<String>,
    pub ip_subject: String,
}

/// What a customer who left with a broker asks for (criterion 72). The agency reads that the request
/// was recorded, in the same words whether the customer arrived or waits, and never the answer.
pub struct CustomerRequestUseCase {
    pub requests: Arc<dyn DepartureRequestRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub limits: Arc<dyn Limits>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub storage: Arc<dyn Storage>,
}

pub(crate) fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("customer:manage")?;
    actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    Ok(())
}

/// Eleven digits may be a CPF or a phone.
pub(super) fn searched(number: &str) -> Result<SearchedNumber, UseCaseError> {
    let types = [DocumentType::Cpf, DocumentType::Cnpj].into_iter();
    let documents: Vec<String> = types
        .filter_map(|document_type| Document::parse(document_type, number).ok())
        .map(|document| document.number().to_owned())
        .collect();
    let whatsapp = WhatsApp::parse(number).ok();
    if documents.is_empty() && whatsapp.is_none() {
        return Err(UseCaseError::validation(
            "number",
            "Digite o número inteiro.",
        ));
    }
    Ok(SearchedNumber {
        documents,
        whatsapp: whatsapp.map(|whatsapp| whatsapp.as_e164().to_owned()),
    })
}

fn unexpected(field: &str) -> UseCaseError {
    UseCaseError::validation(field, "Este campo não serve para este pedido.")
}

/// Only a correction says what to do, and always.
pub(super) fn note_of(
    kind: CustomerRequestKind,
    note: Option<String>,
) -> Result<Option<String>, UseCaseError> {
    match kind {
        CustomerRequestKind::Correction => {
            let note = text::paragraph("note", note, MAX_TEXT)?;
            let missing = || UseCaseError::validation("note", "Diga o que corrigir.");
            note.ok_or_else(missing).map(Some)
        }
        CustomerRequestKind::Erasure if note.is_some() => Err(unexpected("note")),
        CustomerRequestKind::Erasure => Ok(None),
    }
}

impl CustomerRequestUseCase {
    pub async fn search(
        &self,
        actor: &Actor,
        number: &str,
        name: Option<String>,
    ) -> Result<Vec<FoundCustomer>, UseCaseError> {
        authorize(actor)?;
        let number = searched(number)?;
        let name = text::line("name", name, TITLE)?;
        // Two people may use the same WhatsApp, and the wrong one would be erased.
        if name.is_none() && number.whatsapp.is_some() {
            return Err(UseCaseError::validation(
                "name",
                if number.documents.is_empty() {
                    "Digite também o nome da pessoa, ou procure pelo CPF ou CNPJ inteiro."
                } else {
                    "Este número também pode ser um celular. Digite o nome da pessoa."
                },
            ));
        }
        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(SEARCHES_PER_PERSON, &person)])
            .await?;
        let found = self
            .requests
            .search(actor, &number, name.as_deref())
            .await?;
        let members = self.members.list(actor.workspace_id()).await?;
        let name_of = |user_id: Uuid| {
            let member = members.iter().find(|member| member.user_id == user_id);
            member.map(|member| member.name.clone())
        };
        Ok(found
            .into_iter()
            .map(|one| FoundCustomer {
                departure_id: one.departure_id,
                contact_id: one.contact_id,
                broker_name: name_of(one.user_id),
                left_on: clock::business_date(one.left_at),
            })
            .collect())
    }

    pub async fn record(
        &self,
        actor: &Actor,
        request: RecordCustomerRequest,
    ) -> Result<(), UseCaseError> {
        authorize(actor)?;
        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(REQUESTS_PER_PERSON, &person)])
            .await?;
        let note = note_of(request.kind, request.note)?;
        if request.kind == CustomerRequestKind::Erasure {
            let password = request.current_password.unwrap_or_default();
            self.passwords
                .check(actor.user_id(), &password, &request.ip_subject)
                .await?;
        }
        let new = NewCustomerRequest {
            departure_id: request.departure_id,
            contact_id: request.contact_id,
            kind: request.kind,
            note,
            shown: request.shown,
        };
        for key in self.requests.record(actor, new, clock::now()).await? {
            delete_file(self.storage.as_ref(), actor.workspace_id(), &key).await;
        }
        Ok(())
    }

    pub async fn list(
        &self,
        user_id: Uuid,
        departure_id: Uuid,
    ) -> Result<Vec<CustomerRequest>, UseCaseError> {
        let requests = self
            .requests
            .list(user_id, departure_id, clock::now())
            .await?;
        requests.ok_or(UseCaseError::NotFound("departure"))
    }

    /// The rental that still keeps what waits, if any.
    pub async fn answer(
        &self,
        request: AnswerCustomerRequest,
    ) -> Result<Option<KeptByRental>, UseCaseError> {
        let AnswerCustomerRequest {
            user_id,
            key,
            reply,
            ..
        } = request;
        let kind = self.requests.kind_of(user_id, key).await?;
        let kind = kind.ok_or(UseCaseError::NotFound("customer request"))?;
        let reply = match reply {
            CustomerRequestReply::Contested {
                reason,
                saw_document,
            } => {
                let reason = text::paragraph("reason", Some(reason), MAX_TEXT)?
                    .ok_or_else(|| UseCaseError::validation("reason", "Escreva o motivo."))?;
                CustomerRequestReply::Contested {
                    reason,
                    saw_document,
                }
            }
            CustomerRequestReply::Done { saw_arrival } => {
                if kind == CustomerRequestKind::Erasure {
                    let password = request.current_password.unwrap_or_default();
                    self.passwords
                        .check(user_id, &password, &request.ip_subject)
                        .await?;
                }
                CustomerRequestReply::Done { saw_arrival }
            }
        };
        self.requests
            .answer(user_id, key, reply, clock::now())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_searched_as_everything_it_may_be_and_only_whole() {
        let documents = |number: &str| searched(number).unwrap().documents;
        let whatsapp = |number: &str| searched(number).unwrap().whatsapp;
        assert_eq!(documents("529.982.247-25"), ["52998224725"]);
        assert_eq!(documents("11.222.333/0001-81"), ["11222333000181"]);
        assert_eq!(
            whatsapp("(62) 98765-4321").as_deref(),
            Some("+5562987654321")
        );
        assert!(documents("(62) 98765-4321").is_empty());
        for part in ["", "529982", "4321", "Cliente"] {
            let refused = searched(part).err().unwrap();
            assert_eq!(refused.status(), 422, "{part}");
        }
    }
}
