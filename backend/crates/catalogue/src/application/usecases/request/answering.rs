use shared_kernel::{Actor, AuditAction, AuditChanges, OutboxEvent, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{AddressRequests, ReceivedRequest, SentRequest, not_found, record};
use crate::application::door::ACT;
use crate::application::repositories::traits::{Answer, Change, Ending, LockedRequest, Party};
use crate::enterprise::entities::{AddressRequest, EndCause, Status};

const TERMS: [i16; 3] = [7, 15, 30];
/// The text of the mark "O proprietário concordou em mostrar o endereço a este corretor.".
const OWNER_AGREED_VERSION: i16 = 1;

pub struct Release {
    pub version: i64,
    pub days: i16,
    pub owner_agreed_version: i16,
}

fn changed_meanwhile() -> UseCaseError {
    UseCaseError::Conflict("catalogue request".into())
}

fn status_record(
    actor: &Actor,
    request: &AddressRequest,
    status: Status,
    released_until: Option<String>,
) -> Result<OutboxEvent, UseCaseError> {
    let statuses = vec![request.status.as_str(), status.as_str()];
    let mut changes = AuditChanges::new().value("status", statuses);
    if let Some(day) = released_until {
        changes = changes.value("released_until", day);
    }
    record(actor, AuditAction::Updated, request.id, changes)
}

impl AddressRequests {
    /// Of the own side, with the version that the person read, and still in this status at `now`.
    async fn locked(
        &self,
        party: Party,
        (id, version): (Uuid, i64),
        status: Status,
    ) -> Result<(Box<dyn LockedRequest>, AddressRequest, OffsetDateTime), UseCaseError> {
        let locked = self.requests.lock(party, id).await?;
        let locked = locked.ok_or_else(not_found)?;
        let now = clock::now();
        let request = locked.request().clone().at(now);
        if (request.version, request.status) != (version, status) {
            return Err(changed_meanwhile());
        }
        Ok((locked, request, now))
    }

    pub async fn withdraw(
        &self,
        actor: &Actor,
        sent: Result<(Uuid, i64), UseCaseError>,
    ) -> Result<SentRequest, UseCaseError> {
        actor.require_change()?;
        let entered = self.door.enter(actor, ACT).await?;
        let party = Party::Asker(actor.workspace_id());
        let (locked, request, now) = self.locked(party, sent?, Status::Open).await?;
        let change = Change {
            status: Status::Withdrawn,
            answer: None,
            ended: Some((now, None)),
            record: status_record(actor, &request, Status::Withdrawn, None)?,
        };
        let request = locked.change(change).await?;
        self.sent_one(&entered, request).await
    }

    pub async fn refuse(
        &self,
        actor: &Actor,
        sent: Result<(Uuid, i64), UseCaseError>,
    ) -> Result<ReceivedRequest, UseCaseError> {
        actor.require_change()?;
        self.door.enter(actor, ACT).await?;
        let sent = sent?;
        let member_id = self.member(actor).await?;
        let party = Party::Captor(actor.workspace_id());
        let (locked, request, now) = self.locked(party, sent, Status::Open).await?;
        let change = Change {
            status: Status::Refused,
            answer: Some(Answer {
                at: now,
                member_id,
                released: None,
            }),
            ended: None,
            record: status_record(actor, &request, Status::Refused, None)?,
        };
        let request = locked.change(change).await?;
        self.received_one(actor, request).await
    }

    pub async fn release(
        &self,
        actor: &Actor,
        sent: Result<(Uuid, Release), UseCaseError>,
    ) -> Result<ReceivedRequest, UseCaseError> {
        actor.require_change()?;
        let entered = self.door.enter(actor, ACT).await?;
        let (id, release) = sent?;
        if !TERMS.contains(&release.days) {
            let message = "Escolha por quanto tempo: 7, 15 ou 30 dias.";
            return Err(UseCaseError::validation("days", message));
        }
        if release.owner_agreed_version != OWNER_AGREED_VERSION {
            let message = "Confirme com o proprietário antes de liberar.";
            return Err(UseCaseError::validation("owner_agreed_version", message));
        }
        let member_id = self.member(actor).await?;
        let party = Party::Captor(actor.workspace_id());
        let (locked, request, now) = self
            .locked(party, (id, release.version), Status::Open)
            .await?;
        // With the request locked: what raises a number after this reading ends the release by its event, and nothing
        // opens meanwhile, because the opening compares the numbers again.
        if let Some(cause) = self.dead(&request).await? {
            drop(locked);
            self.requests.end(Ending::Request(id, cause), now).await?;
            return Err(changed_meanwhile());
        }
        let mut brokers = entered.brokers.iter();
        if !brokers.any(|broker| Some(broker.workspace_id) == request.asker_workspace_id) {
            let message = "Este corretor não está no catálogo agora. Tente mais tarde.";
            return Err(UseCaseError::Refused(message.into()));
        }
        let until = clock::business_date(now) + Duration::days(release.days.into());
        let change = Change {
            status: Status::Released,
            answer: Some(Answer {
                at: now,
                member_id,
                released: Some((release.owner_agreed_version, until)),
            }),
            ended: None,
            record: status_record(actor, &request, Status::Released, Some(until.to_string()))?,
        };
        let request = locked.change(change).await?;
        self.received_one(actor, request).await
    }

    pub async fn end(
        &self,
        actor: &Actor,
        sent: Result<(Uuid, i64), UseCaseError>,
    ) -> Result<ReceivedRequest, UseCaseError> {
        actor.require_change()?;
        self.door.enter(actor, ACT).await?;
        let party = Party::Captor(actor.workspace_id());
        let (locked, request, now) = self.locked(party, sent?, Status::Released).await?;
        let change = Change {
            status: Status::Ended,
            answer: None,
            ended: Some((now, Some(EndCause::Captor))),
            record: status_record(actor, &request, Status::Ended, None)?,
        };
        let request = locked.change(change).await?;
        self.received_one(actor, request).await
    }
}
