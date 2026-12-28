use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, PageRequest, UseCaseError, clock,
};

use crate::application::door::{ACT, CatalogueDoor, LOOK, RULES_VERSION, not_found};
use crate::application::ports::{BrokerDirectory, DeskFilter, MissingItem, OfferDesk};
use crate::application::repositories::traits::{
    BlockRepository, Participant, ParticipantRepository,
};
use crate::application::switches::CatalogueSwitches;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Participation {
    pub is_open: bool,
    pub is_blocked: bool,
    pub missing: Vec<MissingItem>,
    pub participant: Option<Participant>,
    pub has_offers: bool,
}

pub struct SaveParticipationRequest {
    pub version: i64,
    pub partner_whatsapp: String,
    pub accepted_rules_version: i16,
}

/// The only part that does not pass `CatalogueDoor::enter`: it says what is missing to pass it, and nothing of anybody.
#[derive(Clone)]
pub struct ParticipationUseCase {
    pub switches: Arc<CatalogueSwitches>,
    pub door: CatalogueDoor,
    pub brokers: Arc<dyn BrokerDirectory>,
    pub blocks: Arc<dyn BlockRepository>,
    pub participants: Arc<dyn ParticipantRepository>,
    pub desk: Arc<dyn OfferDesk>,
}

impl ParticipationUseCase {
    pub async fn get(&self, actor: &Actor) -> Result<Participation, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let mut listed = self.switches.listed().into_iter();
        let account = listed
            .find(|account| account.workspace_id == workspace_id)
            .ok_or_else(not_found)?;
        actor.require(LOOK)?;
        if !self.blocks.blocked(&[workspace_id]).await?.is_empty() {
            return Ok(Participation {
                is_blocked: true,
                ..Participation::default()
            });
        }
        let participant = self.participants.find(workspace_id).await?;
        let has_accepted = participant
            .as_ref()
            .is_some_and(|saved| saved.rules_version == RULES_VERSION);
        let filter = DeskFilter {
            is_offered: true,
            ..DeskFilter::default()
        };
        let one = PageRequest::new(None, Some(1))?;
        let (_, offers) = self.desk.list(actor, &filter, one).await?;
        Ok(Participation {
            is_open: has_accepted && self.takes_part(actor).await?,
            is_blocked: false,
            missing: self.brokers.missing(&account).await?,
            participant,
            has_offers: offers > 0,
        })
    }

    /// `request` is read only for who takes part and may act.
    pub async fn save(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<SaveParticipationRequest, UseCaseError>,
    ) -> Result<Participation, UseCaseError> {
        actor.require_change()?;
        if !self.takes_part(actor).await? {
            return Err(not_found());
        }
        actor.require(ACT)?;
        let request = request()?;
        if request.accepted_rules_version != RULES_VERSION {
            return Err(UseCaseError::validation(
                "accepted_rules_version",
                "As regras do catálogo mudaram. Atualize a página e leia de novo.",
            ));
        }
        let partner_whatsapp = whatsapp(&request.partner_whatsapp)?;
        let workspace_id = actor.workspace_id();
        // Saved already: the answer of the first time was lost.
        let is_done = |saved: &Option<Participant>| {
            saved.as_ref().is_some_and(|saved| {
                saved.rules_version == RULES_VERSION && saved.partner_whatsapp == partner_whatsapp
            })
        };
        let before = self.participants.find(workspace_id).await?;
        if !is_done(&before) {
            let member_id = self
                .brokers
                .member_of(workspace_id, actor.user_id())
                .await?
                .ok_or(UseCaseError::Forbidden)?;
            let after = Participant {
                workspace_id,
                partner_whatsapp: partner_whatsapp.clone(),
                rules_version: RULES_VERSION,
                version: request.version.saturating_add(1),
            };
            let audit = audit(actor, before.as_ref(), &after).into_event(workspace_id)?;
            let is_saved = self
                .participants
                .save(&after, member_id, clock::now(), &audit)
                .await?;
            if !is_saved && !is_done(&self.participants.find(workspace_id).await?) {
                return Err(UseCaseError::Conflict("participant".into()));
            }
        }
        self.get(actor).await
    }

    async fn takes_part(&self, actor: &Actor) -> Result<bool, UseCaseError> {
        let brokers = self.door.taking_part().await?;
        let mut accounts = brokers.iter().map(|broker| broker.workspace_id);
        Ok(accounts.any(|id| id == actor.workspace_id()))
    }
}

fn audit(actor: &Actor, before: Option<&Participant>, after: &Participant) -> AuditEntry {
    let mut changes = AuditChanges::new();
    if before.is_none_or(|before| before.partner_whatsapp != after.partner_whatsapp) {
        changes = changes.changed("partner_whatsapp");
    }
    if before.is_none_or(|before| before.rules_version != after.rules_version) {
        changes = changes.value("rules_version", after.rules_version);
    }
    let action = match before {
        Some(_) => AuditAction::Updated,
        None => AuditAction::Created,
    };
    let entity = "catalogue_participation";
    AuditEntry::new(actor, action, entity, after.workspace_id, changes)
}

/// E.164. Without `+`, it is a number of Brazil.
fn whatsapp(value: &str) -> Result<String, UseCaseError> {
    let value = value.trim();
    let is_mark = |one: char| matches!(one, ' ' | '-' | '.' | '(' | ')');
    let digits = value.strip_prefix('+').unwrap_or(value);
    let digits = digits.replace(is_mark, "");
    let digits = match digits.len() {
        10 | 11 if !value.starts_with('+') => format!("55{digits}"),
        _ => digits,
    };
    let is_brazilian = digits.starts_with("55");
    let is_valid = digits.chars().all(|one| one.is_ascii_digit())
        && !digits.starts_with('0')
        && if is_brazilian {
            matches!(digits.len(), 12 | 13)
        } else {
            value.starts_with('+') && (8..=15).contains(&digits.len())
        };
    if !is_valid {
        let message = "Informe um WhatsApp válido.";
        return Err(UseCaseError::validation("partner_whatsapp", message));
    }
    Ok(format!("+{digits}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_kept_with_its_country() {
        for (typed, kept) in [
            ("(62) 90000-0001", "+5562900000001"),
            ("5562900000001", "+5562900000001"),
            ("+55 62 90000-0001", "+5562900000001"),
            ("+351 912 345 678", "+351912345678"),
        ] {
            assert_eq!(whatsapp(typed).unwrap(), kept);
        }
        for wrong in [
            "",
            "+",
            "900000001",
            "351912345678",
            "+0123456789",
            "+5562900000",
            "62 90000-0001 r 2",
            "٦٢٩٠٠٠٠٠٠٠٠",
        ] {
            let error = whatsapp(wrong).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("partner_whatsapp"), "{wrong}");
        }
    }
}
