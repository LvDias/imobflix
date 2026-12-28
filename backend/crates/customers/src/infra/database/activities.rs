use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use sqlx::types::Json;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::stored;
use crate::application::attempt::Attempt;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, EntryFate, HistoryChange, Proposal,
    RequestStatus,
};
use crate::enterprise::value_objects::{
    LossReason, Ownership, PartyRole, ProposalSide, ProposalStatus, RecordKind, StageKind,
};

time::serde::format_description!(iso_date, Date, "[year]-[month]-[day]");

pub const COLUMNS: &str = "id, workspace_id, version, contact_id, deal_id, author_id, kind, body, amount_cents, details, occurred_at";

#[derive(sqlx::FromRow)]
pub struct ActivityRow {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    author_id: Option<Uuid>,
    kind: String,
    body: Option<String>,
    amount_cents: Option<i64>,
    details: Option<Json<Details>>,
    occurred_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Details {
    Values {
        from_cents: Option<i64>,
        to_cents: Option<i64>,
    },
    Change {
        from: String,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kinds: Option<[String; 2]>,
    },
    User {
        user_id: Uuid,
    },
    Role {
        role: String,
    },
    Reason {
        reason: String,
    },
    Form {
        form_name: String,
    },
    Fields {
        fields: Vec<String>,
    },
    Ownership {
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
    },
    Referral {
        referrer_ids: Vec<Uuid>,
    },
    Proposal(ProposalDetails),
    ProposalAnswer {
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proposal_id: Option<Uuid>,
    },
}

#[derive(Serialize, Deserialize)]
pub struct ProposalDetails {
    made_by: String,
    #[serde(with = "iso_date::option")]
    valid_until: Option<Date>,
    status: String,
    answers_id: Option<Uuid>,
}

impl From<&Proposal> for ProposalDetails {
    fn from(proposal: &Proposal) -> Self {
        Self {
            made_by: proposal.made_by.as_str().into(),
            valid_until: proposal.valid_until,
            status: proposal.status.as_str().into(),
            answers_id: proposal.answers_id,
        }
    }
}

impl ProposalDetails {
    pub fn read(&self) -> Option<Proposal> {
        Some(Proposal {
            made_by: ProposalSide::parse(&self.made_by)?,
            valid_until: self.valid_until,
            status: ProposalStatus::parse(&self.status)?,
            answers_id: self.answers_id,
        })
    }
}

#[derive(Default)]
struct Columns<'a> {
    kind: &'static str,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    body: Option<&'a str>,
    amount_cents: Option<i64>,
    details: Option<Details>,
}

impl<'a> From<&'a ActivityContent> for Columns<'a> {
    fn from(content: &'a ActivityContent) -> Self {
        let (deal_id, change) = match content {
            ActivityContent::Record {
                target,
                kind,
                text,
                amount_cents,
                proposal,
            } => {
                let (contact_id, deal_id) = match *target {
                    ActivityTarget::Contact(id) => (Some(id), None),
                    ActivityTarget::Deal(id) => (None, Some(id)),
                };
                return Self {
                    kind: kind.as_str(),
                    contact_id,
                    deal_id,
                    body: text.as_deref(),
                    amount_cents: *amount_cents,
                    details: proposal
                        .as_ref()
                        .map(|proposal| Details::Proposal(proposal.into())),
                };
            }
            ActivityContent::History { deal_id, change } => (*deal_id, change),
        };
        let base = Self {
            deal_id,
            ..Self::default()
        };
        let party = |kind, contact_id: &Uuid, details| Self {
            kind,
            contact_id: Some(*contact_id),
            deal_id,
            details: Some(details),
            ..Self::default()
        };
        let role = |role: &PartyRole| Details::Role {
            role: role.as_str().into(),
        };
        let referral = |referrer_ids: &Vec<Uuid>| Details::Referral {
            referrer_ids: referrer_ids.clone(),
        };
        match change {
            HistoryChange::DealCreated => Self {
                kind: "deal_created",
                ..base
            },
            HistoryChange::StageChanged { from, to, kinds } => Self {
                kind: "stage_changed",
                details: Some(Details::Change {
                    from: from.clone(),
                    to: to.clone(),
                    kinds: kinds.map(|kinds| kinds.map(|kind| kind.as_str().into())),
                }),
                ..base
            },
            HistoryChange::ValueChanged { from, to } => Self {
                kind: "value_changed",
                details: Some(Details::Values {
                    from_cents: *from,
                    to_cents: *to,
                }),
                ..base
            },
            HistoryChange::AssigneeAdded { user_id } => Self {
                kind: "assignee_added",
                details: Some(Details::User { user_id: *user_id }),
                ..base
            },
            HistoryChange::AssigneeRemoved { user_id } => Self {
                kind: "assignee_removed",
                details: Some(Details::User { user_id: *user_id }),
                ..base
            },
            HistoryChange::PartyAdded {
                contact_id,
                role: added,
            } => party("party_added", contact_id, role(added)),
            HistoryChange::PartyRemoved {
                contact_id,
                role: removed,
            } => party("party_removed", contact_id, role(removed)),
            HistoryChange::PartyRoleChanged {
                contact_id,
                from,
                to,
            } => party(
                "party_role_changed",
                contact_id,
                Details::Change {
                    from: from.as_str().into(),
                    to: to.as_str().into(),
                    kinds: None,
                },
            ),
            HistoryChange::DealClosed { sale_value_cents } => Self {
                kind: "deal_closed",
                amount_cents: *sale_value_cents,
                ..base
            },
            HistoryChange::DealLost { reason, text } => Self {
                kind: "deal_lost",
                body: text.as_deref(),
                details: reason.map(|reason| Details::Reason {
                    reason: reason.as_str().into(),
                }),
                ..base
            },
            HistoryChange::DealReopened { reason } => Self {
                kind: "deal_reopened",
                body: reason.as_deref(),
                ..base
            },
            HistoryChange::SiteForm {
                contact_id,
                form_name,
                message,
            } => Self {
                body: message.as_deref(),
                ..party(
                    "site_form",
                    contact_id,
                    Details::Form {
                        form_name: form_name.clone(),
                    },
                )
            },
            HistoryChange::OwnershipRequested { contact_id, to } => party(
                "ownership_requested",
                contact_id,
                Details::Ownership {
                    to: to.as_str().into(),
                    status: None,
                },
            ),
            HistoryChange::OwnershipAnswered {
                contact_id,
                to,
                status,
            } => party(
                "ownership_answered",
                contact_id,
                Details::Ownership {
                    to: to.as_str().into(),
                    status: Some(status.as_str().into()),
                },
            ),
            HistoryChange::ContactEdited { contact_id, fields } => party(
                "contact_edited",
                contact_id,
                Details::Fields {
                    fields: fields.clone(),
                },
            ),
            HistoryChange::ContactMerged { contact_id } => Self {
                kind: "contact_merged",
                contact_id: Some(*contact_id),
                ..base
            },
            HistoryChange::ContactAssigned { contact_id } => Self {
                kind: "contact_assigned",
                contact_id: Some(*contact_id),
                ..base
            },
            HistoryChange::DealEdited { fields } => Self {
                kind: "deal_edited",
                details: Some(Details::Fields {
                    fields: fields.clone(),
                }),
                ..base
            },
            HistoryChange::ReferralChanged {
                contact_id,
                referrer_ids,
                reason,
            } => Self {
                body: reason.as_deref(),
                ..party("referral_changed", contact_id, referral(referrer_ids))
            },
            HistoryChange::ReferralRemoved {
                contact_id,
                referrer_ids,
                reason,
            } => Self {
                body: reason.as_deref(),
                ..party("referral_removed", contact_id, referral(referrer_ids))
            },
            HistoryChange::ProposalAnswered {
                proposal_id,
                status,
                amount_cents,
            } => Self {
                kind: "proposal_answered",
                amount_cents: *amount_cents,
                details: status.map(|status| Details::ProposalAnswer {
                    status: status.as_str().into(),
                    proposal_id: *proposal_id,
                }),
                ..base
            },
        }
    }
}

/// An entry of the history as it goes with a broker who leaves.
#[derive(Serialize, Deserialize)]
pub struct PackagedEntry {
    kind: String,
    occurred_at: OffsetDateTime,
    is_by_the_broker: bool,
    contact_id: Option<Uuid>,
    body: Option<String>,
    amount_cents: Option<i64>,
    details: Option<Details>,
}

impl PackagedEntry {
    /// Of an entry that does not stay.
    pub fn new(data: &ActivityData, fate: EntryFate, is_by_the_broker: bool) -> Self {
        let columns = Columns::from(&data.content);
        let is_whole = fate != EntryFate::OnlyKindAndDate;
        let mut details = columns.details.filter(|_| is_whole);
        // An id of the agency: the copy has its own.
        match &mut details {
            Some(Details::Proposal(proposal)) => proposal.answers_id = None,
            Some(Details::ProposalAnswer { proposal_id, .. }) => *proposal_id = None,
            _ => {}
        }
        Self {
            kind: columns.kind.into(),
            occurred_at: data.occurred_at,
            is_by_the_broker,
            contact_id: columns.contact_id,
            body: columns
                .body
                .filter(|_| fate == EntryFate::Goes)
                .map(str::to_string),
            amount_cents: columns.amount_cents.filter(|_| is_whole),
            details,
        }
    }

    pub fn is_loss(&self) -> bool {
        self.kind == "deal_lost"
    }

    pub fn has_details(&self) -> bool {
        self.details.is_some()
    }

    pub fn contact_id(&self) -> Option<Uuid> {
        self.contact_id
    }
}

impl TryFrom<ActivityRow> for Activity {
    type Error = UseCaseError;

    fn try_from(row: ActivityRow) -> Result<Self, Self::Error> {
        let content = stored("activities", content(&row))?;
        let data = ActivityData {
            author_id: row.author_id,
            occurred_at: row.occurred_at,
            content,
        };
        Ok(Activity::restore(
            row.id,
            row.workspace_id,
            row.version,
            data,
        ))
    }
}

fn content(row: &ActivityRow) -> Option<ActivityContent> {
    let details = row.details.as_ref().map(|details| &details.0);
    if let Some(kind) = RecordKind::parse(&row.kind) {
        let target = match row.deal_id {
            Some(deal_id) => ActivityTarget::Deal(deal_id),
            None => ActivityTarget::Contact(row.contact_id?),
        };
        return Some(ActivityContent::Record {
            target,
            kind,
            text: row.body.clone(),
            amount_cents: row.amount_cents,
            proposal: match details {
                Some(Details::Proposal(proposal)) => Some(proposal.read()?),
                _ => None,
            },
        });
    }
    let change = match (row.kind.as_str(), details) {
        ("deal_created", None) => HistoryChange::DealCreated,
        ("stage_changed", Some(Details::Change { from, to, kinds })) => {
            HistoryChange::StageChanged {
                from: from.clone(),
                to: to.clone(),
                kinds: match kinds {
                    Some([from, to]) => Some([StageKind::parse(from)?, StageKind::parse(to)?]),
                    None => None,
                },
            }
        }
        (
            "value_changed",
            Some(Details::Values {
                from_cents,
                to_cents,
            }),
        ) => HistoryChange::ValueChanged {
            from: *from_cents,
            to: *to_cents,
        },
        ("assignee_added", Some(Details::User { user_id })) => {
            HistoryChange::AssigneeAdded { user_id: *user_id }
        }
        ("assignee_removed", Some(Details::User { user_id })) => {
            HistoryChange::AssigneeRemoved { user_id: *user_id }
        }
        ("party_added", Some(Details::Role { role })) => HistoryChange::PartyAdded {
            contact_id: row.contact_id?,
            role: PartyRole::parse(role)?,
        },
        ("party_removed", Some(Details::Role { role })) => HistoryChange::PartyRemoved {
            contact_id: row.contact_id?,
            role: PartyRole::parse(role)?,
        },
        ("party_role_changed", Some(Details::Change { from, to, .. })) => {
            HistoryChange::PartyRoleChanged {
                contact_id: row.contact_id?,
                from: PartyRole::parse(from)?,
                to: PartyRole::parse(to)?,
            }
        }
        ("deal_closed", None) => HistoryChange::DealClosed {
            sale_value_cents: row.amount_cents,
        },
        ("deal_lost", Some(Details::Reason { reason })) => HistoryChange::DealLost {
            reason: Some(LossReason::parse(reason)?),
            text: row.body.clone(),
        },
        ("deal_lost", None) => HistoryChange::DealLost {
            reason: None,
            text: None,
        },
        ("deal_reopened", None) => HistoryChange::DealReopened {
            reason: row.body.clone(),
        },
        ("site_form", Some(Details::Form { form_name })) => HistoryChange::SiteForm {
            contact_id: row.contact_id?,
            form_name: form_name.clone(),
            message: row.body.clone(),
        },
        ("ownership_requested", Some(Details::Ownership { to, status: None })) => {
            HistoryChange::OwnershipRequested {
                contact_id: row.contact_id?,
                to: Ownership::parse(to)?,
            }
        }
        (
            "ownership_answered",
            Some(Details::Ownership {
                to,
                status: Some(status),
            }),
        ) => HistoryChange::OwnershipAnswered {
            contact_id: row.contact_id?,
            to: Ownership::parse(to)?,
            status: RequestStatus::parse(status)?,
        },
        ("contact_edited", Some(Details::Fields { fields })) => HistoryChange::ContactEdited {
            contact_id: row.contact_id?,
            fields: fields.clone(),
        },
        ("contact_merged", None) => HistoryChange::ContactMerged {
            contact_id: row.contact_id?,
        },
        ("contact_assigned", None) => HistoryChange::ContactAssigned {
            contact_id: row.contact_id?,
        },
        ("deal_edited", Some(Details::Fields { fields })) => HistoryChange::DealEdited {
            fields: fields.clone(),
        },
        ("referral_changed", Some(Details::Referral { referrer_ids })) => {
            HistoryChange::ReferralChanged {
                contact_id: row.contact_id?,
                referrer_ids: referrer_ids.clone(),
                reason: row.body.clone(),
            }
        }
        ("referral_removed", Some(Details::Referral { referrer_ids })) => {
            HistoryChange::ReferralRemoved {
                contact_id: row.contact_id?,
                referrer_ids: referrer_ids.clone(),
                reason: row.body.clone(),
            }
        }
        (
            "proposal_answered",
            Some(Details::ProposalAnswer {
                status,
                proposal_id,
            }),
        ) => HistoryChange::ProposalAnswered {
            proposal_id: *proposal_id,
            status: Some(ProposalStatus::parse(status)?),
            amount_cents: row.amount_cents,
        },
        ("proposal_answered", None) => HistoryChange::ProposalAnswered {
            proposal_id: None,
            status: None,
            amount_cents: None,
        },
        _ => return None,
    };
    let is_of_contact = matches!(
        change,
        HistoryChange::OwnershipRequested { .. }
            | HistoryChange::OwnershipAnswered { .. }
            | HistoryChange::ContactEdited { .. }
            | HistoryChange::ContactMerged { .. }
            | HistoryChange::ContactAssigned { .. }
            | HistoryChange::ReferralChanged { .. }
            | HistoryChange::ReferralRemoved { .. }
    );
    (is_of_contact == row.deal_id.is_none()).then_some(ActivityContent::History {
        deal_id: row.deal_id,
        change,
    })
}

pub async fn insert(conn: &mut PgConnection, activity: &Activity) -> Result<(), UseCaseError> {
    insert_once(conn, activity, None).await?;
    Ok(())
}

/// False when the attempt already registered one, and then nothing is written.
pub async fn insert_once(
    conn: &mut PgConnection,
    activity: &Activity,
    attempt: Option<Attempt>,
) -> Result<bool, UseCaseError> {
    let data = activity.data();
    let columns = Columns::from(&data.content);
    let inserted = sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, author_id, kind, body, \
         amount_cents, details, occurred_at, version, action_id, action_user_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, now(), now()) \
         ON CONFLICT (workspace_id, action_id) DO NOTHING",
    )
    .bind(activity.id())
    .bind(activity.workspace_id())
    .bind(columns.contact_id)
    .bind(columns.deal_id)
    .bind(data.author_id)
    .bind(columns.kind)
    .bind(columns.body)
    .bind(columns.amount_cents)
    .bind(columns.details.map(Json))
    .bind(data.occurred_at)
    .bind(activity.version())
    .bind(attempt.map(|attempt| attempt.action_id))
    .bind(attempt.map(|attempt| attempt.user_id))
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn insert_all(
    conn: &mut PgConnection,
    activities: &[Activity],
) -> Result<(), UseCaseError> {
    let columns: Vec<_> = activities
        .iter()
        .map(|activity| Columns::from(&activity.data().content))
        .collect();
    let ids: Vec<Uuid> = activities.iter().map(Activity::id).collect();
    let workspace_ids: Vec<Uuid> = activities.iter().map(Activity::workspace_id).collect();
    let versions: Vec<i64> = activities.iter().map(Activity::version).collect();
    let data = || activities.iter().map(Activity::data);
    let author_ids: Vec<Option<Uuid>> = data().map(|data| data.author_id).collect();
    let instants: Vec<OffsetDateTime> = data().map(|data| data.occurred_at).collect();
    let contact_ids: Vec<Option<Uuid>> = columns.iter().map(|row| row.contact_id).collect();
    let deal_ids: Vec<Option<Uuid>> = columns.iter().map(|row| row.deal_id).collect();
    let kinds: Vec<&str> = columns.iter().map(|row| row.kind).collect();
    let bodies: Vec<Option<&str>> = columns.iter().map(|row| row.body).collect();
    let amounts: Vec<Option<i64>> = columns.iter().map(|row| row.amount_cents).collect();
    let details: Vec<Option<Json<&Details>>> = columns
        .iter()
        .map(|row| row.details.as_ref().map(Json))
        .collect();
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, author_id, kind, body, \
         amount_cents, details, occurred_at, version, created_at, updated_at) \
         SELECT *, now(), now() FROM unnest($1::uuid[], $2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[], \
         $6::text[], $7::text[], $8::int8[], $9::jsonb[], $10::timestamptz[], $11::int8[])",
    )
    .bind(ids)
    .bind(workspace_ids)
    .bind(contact_ids)
    .bind(deal_ids)
    .bind(author_ids)
    .bind(kinds)
    .bind(bodies)
    .bind(amounts)
    .bind(details)
    .bind(instants)
    .bind(versions)
    .execute(conn)
    .await?;
    Ok(())
}

/// Only the broker is named as author: the others are not of this account.
pub async fn insert_packaged(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [contact_id, deal_id]: [Option<Uuid>; 2],
    broker: Uuid,
    entry: &PackagedEntry,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, author_id, kind, body, \
         amount_cents, details, occurred_at, version, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1, now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(contact_id)
    .bind(deal_id)
    .bind(entry.is_by_the_broker.then_some(broker))
    .bind(&entry.kind)
    .bind(&entry.body)
    .bind(entry.amount_cents)
    .bind(entry.details.as_ref().map(Json))
    .bind(entry.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update(
    conn: &mut PgConnection,
    before: &Activity,
    after: &Activity,
) -> Result<(), UseCaseError> {
    let data = after.data();
    let columns = Columns::from(&data.content);
    let updated = sqlx::query(
        "UPDATE customers.activities SET kind = $3, body = $4, amount_cents = $5, occurred_at = $6, \
         version = $8, details = $9, updated_at = now() \
         WHERE workspace_id = $1 AND id = $2 AND version = $7 AND deleted_at IS NULL",
    )
    .bind(after.workspace_id())
    .bind(after.id())
    .bind(columns.kind)
    .bind(columns.body)
    .bind(columns.amount_cents)
    .bind(data.occurred_at)
    .bind(before.version())
    .bind(after.version())
    .bind(columns.details.map(Json))
    .execute(conn)
    .await
    .map_err(another_accepted)?;
    if updated.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("activity".into()));
    }
    Ok(())
}

fn another_accepted(error: sqlx::Error) -> UseCaseError {
    match &error {
        sqlx::Error::Database(database)
            if database.constraint() == Some("activities_accepted_proposal_unique") =>
        {
            UseCaseError::Refused(
                "Este negócio já tem uma proposta aceita. Desfaça a resposta dela antes.".into(),
            )
        }
        _ => error.into(),
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::{activities_of_deal, insert_contact, insert_deal};

    #[sqlx::test(migrations = "./migrations")]
    async fn every_kind_round_trips_and_none_joins_two_workspaces(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        let deal = insert_deal(&pool, &[&contact]).await;
        let (contact_id, deal_id, user_id) = (contact.id(), deal.id(), Uuid::now_v7());
        let [buyer, seller] = [PartyRole::Buyer, PartyRole::Seller];
        let changes = [
            HistoryChange::StageChanged {
                from: "Novo".into(),
                to: "Visita".into(),
                kinds: None,
            },
            HistoryChange::StageChanged {
                from: "Visita".into(),
                to: "Documentação".into(),
                kinds: Some([StageKind::Open, StageKind::Documentation]),
            },
            HistoryChange::ValueChanged {
                from: None,
                to: Some(35_000_000),
            },
            HistoryChange::ValueChanged {
                from: Some(1),
                to: None,
            },
            HistoryChange::AssigneeAdded { user_id },
            HistoryChange::AssigneeRemoved { user_id },
            HistoryChange::PartyAdded {
                contact_id,
                role: buyer,
            },
            HistoryChange::PartyRemoved {
                contact_id,
                role: seller,
            },
            HistoryChange::PartyRoleChanged {
                contact_id,
                from: buyer,
                to: seller,
            },
            HistoryChange::DealClosed {
                sale_value_cents: Some(35_000_000),
            },
            HistoryChange::DealClosed {
                sale_value_cents: None,
            },
            HistoryChange::DealLost {
                reason: Some(LossReason::Other),
                text: Some("Mudou de cidade".into()),
            },
            HistoryChange::DealLost {
                reason: None,
                text: None,
            },
            HistoryChange::DealReopened {
                reason: Some("Voltou".into()),
            },
            HistoryChange::SiteForm {
                contact_id,
                form_name: "Contato".into(),
                message: Some("Quero\nvisitar".into()),
            },
            HistoryChange::ProposalAnswered {
                proposal_id: Some(Uuid::now_v7()),
                status: Some(ProposalStatus::Withdrawn),
                amount_cents: Some(10),
            },
            HistoryChange::ProposalAnswered {
                proposal_id: None,
                status: None,
                amount_cents: None,
            },
        ];
        let with_a_state = ActivityContent::Record {
            target: ActivityTarget::Deal(deal_id),
            kind: RecordKind::Proposal,
            text: None,
            amount_cents: Some(10),
            proposal: Some(Proposal {
                made_by: ProposalSide::Owner,
                valid_until: Some(time::macros::date!(2099 - 01 - 10)),
                status: ProposalStatus::Accepted,
                answers_id: Some(user_id),
            }),
        };
        let records = RecordKind::ALL.iter().map(|kind| ActivityContent::Record {
            target: ActivityTarget::Deal(deal_id),
            kind: *kind,
            text: Some("Falamos\nhoje".into()),
            amount_cents: (*kind == RecordKind::Proposal).then_some(10),
            proposal: None,
        });
        let contents = changes
            .into_iter()
            .map(|change| ActivityContent::History {
                deal_id: Some(deal_id),
                change,
            })
            .chain(
                [
                    HistoryChange::OwnershipRequested {
                        contact_id,
                        to: Ownership::Agency,
                    },
                    HistoryChange::OwnershipAnswered {
                        contact_id,
                        to: Ownership::Broker,
                        status: RequestStatus::Refused,
                    },
                    HistoryChange::ReferralChanged {
                        contact_id,
                        referrer_ids: vec![user_id, contact_id],
                        reason: Some("Era a irmã".into()),
                    },
                    HistoryChange::ReferralRemoved {
                        contact_id,
                        referrer_ids: vec![user_id],
                        reason: None,
                    },
                ]
                .map(|change| ActivityContent::History {
                    deal_id: None,
                    change,
                }),
            )
            .chain(records)
            .chain([with_a_state]);
        let now = clock::now();
        let mut conn = pool.acquire().await.unwrap();
        let mut stored = Vec::new();
        for content in contents {
            let data = ActivityData {
                author_id: Some(user_id),
                occurred_at: now,
                content,
            };
            let foreign = Activity::new(bia, data.clone(), now).unwrap();
            assert!(insert(&mut conn, &foreign).await.is_err());
            let activity = Activity::new(ana, data, now).unwrap();
            insert(&mut conn, &activity).await.unwrap();
            stored.push(activity);
        }

        let found = activities_of_deal(&pool, ana, deal_id).await;

        let sql =
            format!("SELECT {COLUMNS} FROM customers.activities WHERE deal_id IS NULL ORDER BY id");
        let rows: Vec<ActivityRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .fetch_all(&pool)
            .await
            .unwrap();
        let of_contact: Vec<Activity> = rows
            .into_iter()
            .map(|row| row.try_into().unwrap())
            .collect();
        let (on_contact, on_deal): (Vec<_>, Vec<_>) = stored
            .into_iter()
            .partition(|activity: &Activity| activity.deal_id().is_none());
        assert_eq!(of_contact.len(), 4);
        assert!(of_contact == on_contact);
        assert!(found[1..] == on_deal);

        assert!(activities_of_deal(&pool, bia, deal_id).await.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_record_of_a_contact_keeps_its_target(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let contact = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let now = clock::now();
        let data = ActivityData {
            author_id: None,
            occurred_at: now,
            content: ActivityContent::Record {
                target: ActivityTarget::Contact(contact.id()),
                kind: RecordKind::Call,
                text: None,
                amount_cents: None,
                proposal: None,
            },
        };
        let activity = Activity::new(workspace_id, data, now).unwrap();
        insert(&mut pool.acquire().await.unwrap(), &activity)
            .await
            .unwrap();

        let row: ActivityRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM customers.activities WHERE contact_id = $1"
        )))
        .bind(contact.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(Activity::try_from(row).unwrap() == activity);
    }
}
