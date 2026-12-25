use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::request::{authorize, note_of, searched};
use crate::application::ports::{AccountPeople, Limit, Limits, MemberDirectory, PasswordCheck};
use crate::application::repositories::traits::{
    BrokerRequest, BrokerRequestAnswer, BrokerRequestRepository, CustomerRequestKind, DueRequest,
    KnownCustomer, NewBrokerRequest, OwnDeparture, WaitingErasure,
};
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::value_objects::text;

const MAX_REASON: usize = 500;
/// The agency answers late from this day on. Nothing is erased because of it [to confirm: LGPD, art. 18].
const DAYS_TO_ANSWER: Duration = Duration::days(10);

/// How long the reason of a no is kept when the customer is already erased [to confirm with the lawyer].
const DAYS_OF_A_REASON: Duration = Duration::days(90);

const SEARCHES_PER_PERSON: Limit = Limit {
    scope: "customers.own_searches_per_user",
    max: 30,
    window: Duration::HOUR,
};

const REQUESTS_PER_PERSON: Limit = Limit {
    scope: "customers.own_requests_per_user",
    max: 30,
    window: Duration::DAY,
};

/// Of who left, with the name of who brought them.
pub struct WaitingErasures {
    pub to_confirm: Vec<(WaitingErasure, Option<String>)>,
    pub for_property_copy: Vec<(WaitingErasure, Option<String>)>,
}

pub struct ListedBrokerRequest {
    pub request: BrokerRequest,
    pub broker_name: Option<String>,
    pub is_late: bool,
}

pub struct AnswerBrokerRequest {
    pub id: Uuid,
    pub answer: BrokerRequestAnswer,
    pub current_password: Option<String>,
    pub ip_subject: String,
}

/// What a customer asked a person who left, who passes it on to the agency (criterion 73). They read
/// only that it was sent. The agency decides, and its silence erases nothing.
pub struct BrokerRequestUseCase {
    pub requests: Arc<dyn BrokerRequestRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub limits: Arc<dyn Limits>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub storage: Arc<dyn Storage>,
}

fn is_late(recorded_at: OffsetDateTime, today: Date) -> bool {
    today >= clock::business_date(recorded_at) + DAYS_TO_ANSWER
}

impl BrokerRequestUseCase {
    async fn people_of(&self, workspace_id: Uuid) -> Result<AccountPeople, UseCaseError> {
        Ok(self.members.list(workspace_id).await?.into())
    }

    async fn workspace_of(&self, from: OwnDeparture) -> Result<Uuid, UseCaseError> {
        let found = self.requests.workspace_of(from).await?;
        found.ok_or(UseCaseError::NotFound("departure"))
    }

    pub async fn search(
        &self,
        from: OwnDeparture,
        number: &str,
    ) -> Result<Vec<KnownCustomer>, UseCaseError> {
        self.workspace_of(from).await?;
        let number = searched(number)?;
        let person = from.user_id.to_string();
        self.limits
            .reserve(&[(SEARCHES_PER_PERSON, &person)])
            .await?;
        self.requests.search(from, &number).await
    }

    pub async fn record(&self, new: NewBrokerRequest) -> Result<(), UseCaseError> {
        let workspace_id = self.workspace_of(new.from).await?;
        let person = new.from.user_id.to_string();
        self.limits
            .reserve(&[(REQUESTS_PER_PERSON, &person)])
            .await?;
        let note = note_of(new.kind, new.note)?;
        let people = self.people_of(workspace_id).await?;
        let new = NewBrokerRequest { note, ..new };
        self.requests.record(new, &people, clock::now()).await
    }

    pub async fn list(&self, actor: &Actor) -> Result<Vec<ListedBrokerRequest>, UseCaseError> {
        authorize(actor)?;
        let requests = self.requests.list(actor.workspace_id()).await?;
        let members = self.members.list(actor.workspace_id()).await?;
        let today = clock::business_date(clock::now());
        let listed = requests.into_iter().map(|request| {
            let member = |user_id| members.iter().find(|member| member.user_id == user_id);
            ListedBrokerRequest {
                broker_name: member(request.user_id).map(|member| member.name.clone()),
                is_late: is_late(request.recorded_at, today),
                request,
            }
        });
        Ok(listed.collect())
    }

    pub async fn list_waiting(&self, actor: &Actor) -> Result<WaitingErasures, UseCaseError> {
        authorize(actor)?;
        let workspace_id = actor.workspace_id();
        let to_confirm = self.requests.list_to_confirm(workspace_id).await?;
        let for_a_copy = self
            .requests
            .list_waiting_for_property_copy(workspace_id, clock::now())
            .await?;
        let members = self.members.list(workspace_id).await?;
        let named = |waiting: Vec<WaitingErasure>| {
            let waiting = waiting.into_iter().map(|one| {
                let broker = members.iter().find(|member| member.user_id == one.user_id);
                (one, broker.map(|broker| broker.name.clone()))
            });
            waiting.collect()
        };
        Ok(WaitingErasures {
            to_confirm: named(to_confirm),
            for_property_copy: named(for_a_copy),
        })
    }

    pub async fn answer(
        &self,
        actor: &Actor,
        request: AnswerBrokerRequest,
    ) -> Result<(), UseCaseError> {
        authorize(actor)?;
        let workspace_id = actor.workspace_id();
        let kind = self.requests.kind_of(workspace_id, request.id).await?;
        let kind = kind.ok_or(UseCaseError::NotFound("customer request"))?;
        let answer = match request.answer {
            BrokerRequestAnswer::Refused { .. } if kind == CustomerRequestKind::Correction => {
                return Err(UseCaseError::validation(
                    "answer",
                    "Um pedido para corrigir dados não é recusado.",
                ));
            }
            BrokerRequestAnswer::Refused { reason } => {
                let reason = text::paragraph("reason", Some(reason), MAX_REASON)?
                    .ok_or_else(|| UseCaseError::validation("reason", "Escreva o motivo."))?;
                BrokerRequestAnswer::Refused { reason }
            }
            BrokerRequestAnswer::Done { saw_held, shown } => {
                if kind == CustomerRequestKind::Erasure {
                    if saw_held.is_none() {
                        return Err(UseCaseError::validation(
                            "saw_held",
                            "Atualize a página para ver o que será apagado.",
                        ));
                    }
                    let password = request.current_password.unwrap_or_default();
                    self.passwords
                        .check(actor.user_id(), &password, &request.ip_subject)
                        .await?;
                }
                BrokerRequestAnswer::Done { saw_held, shown }
            }
        };
        let people = self.people_of(workspace_id).await?;
        let storage_keys = self
            .requests
            .answer(actor, request.id, answer, &people, clock::now())
            .await?;
        for key in storage_keys {
            delete_file(self.storage.as_ref(), workspace_id, &key).await;
        }
        Ok(())
    }

    /// Ends what has nothing left to answer, reminds owner and admin, and takes from the agency the copies it
    /// could not lose when it said yes.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        if let Err(error) = self.end_after_the_term(now).await {
            tracing::error!(%error, "requests of customers erased by the term were not ended, will retry");
        }
        if let Err(error) = self.remind(now).await {
            tracing::error!(%error, "requests of customers were not reminded, will retry");
        }
        for due in self.requests.due().await? {
            let request_id = due.request_id;
            match self.settle(due, now).await {
                Ok(storage_keys) => {
                    for key in storage_keys {
                        delete_file(self.storage.as_ref(), due.departed.workspace_id, &key).await;
                    }
                }
                Err(error) => {
                    tracing::error!(%request_id, %error, "a confirmed request of a customer was not applied, will retry");
                }
            }
        }
        Ok(())
    }

    async fn settle(
        &self,
        due: DueRequest,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let people = self.people_of(due.departed.workspace_id).await?;
        self.requests.settle(due, &people, now).await
    }

    async fn end_after_the_term(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        self.requests
            .forget_refusals(now - DAYS_OF_A_REASON)
            .await?;
        for due in self.requests.open_after_the_term().await? {
            let request_id = due.request_id;
            if let Err(error) = self.requests.end_if_not_named(due, now).await {
                tracing::error!(%request_id, %error, "a request of a customer erased by the term was not checked, will retry");
            }
        }
        Ok(())
    }

    async fn remind(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for (request_id, workspace_id) in self.requests.to_remind(now).await? {
            let people = self.people_of(workspace_id).await?;
            if let Err(error) = self.requests.remind(request_id, &people, now).await {
                tracing::error!(%request_id, %error, "nobody was reminded of a request of a customer, will retry");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_late_from_the_tenth_day() {
        let recorded_at = clock::now();
        let after = |days| clock::business_date(recorded_at) + Duration::days(days);
        assert!(!is_late(recorded_at, after(9)));
        assert!(is_late(recorded_at, after(10)));
    }
}
