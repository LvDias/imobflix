use shared_kernel::{UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::{Identification, Profile, StoredFile};
use crate::enterprise::value_objects::{
    CreciCheckDecision, CreciCheckEventKind, CreciCheckReason, CreciCheckSource, CreciStatus,
    CreciType, Document, ProfileFile, ProfileStep,
};

const CHECK_AGAIN_AFTER: Duration = Duration::days(180);
/// Of the text of the question before asking, in `creci-check-card.tsx`. Another text is another version.
pub const CONSENT_VERSION: i32 = 2;
const MESSAGE_CHARS: std::ops::RangeInclusive<usize> = 10..=300;

/// What the others ask: whether this person takes part in what depends on the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreciCheckAnswer {
    Checked {
        on: Date,
    },
    /// Out also of a list written by hand, and with the review off.
    Barred,
    NotChecked,
}

impl CreciCheckAnswer {
    /// `approved_at`: of the last decision, when it is an approval and no request waits. `is_same`: the data of now
    /// is the one that was compared.
    pub fn of(is_barred: bool, approved_at: Option<OffsetDateTime>, is_same: bool) -> Self {
        match approved_at {
            _ if is_barred => Self::Barred,
            Some(_) if !is_same => Self::Barred,
            Some(at) => Self::Checked {
                on: clock::business_date(at),
            },
            None => Self::NotChecked,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreciCheckState {
    NotAsked,
    Waiting,
    RequestChanged,
    Checked,
    DataChanged,
    Refused,
    Suspended,
}

impl CreciCheckState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotAsked => "not_asked",
            Self::Waiting => "waiting",
            Self::RequestChanged => "request_changed",
            Self::Checked => "checked",
            Self::DataChanged => "data_changed",
            Self::Refused => "refused",
            Self::Suspended => "suspended",
        }
    }
}

/// The six things of the profile that are compared, as they are stored. Personal data: it has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct CheckedData {
    pub full_name: String,
    pub professional_name: String,
    pub document: Document,
    pub creci_number: String,
    pub creci_state: String,
    pub creci_type: CreciType,
}

impl CheckedData {
    /// None while one of the six was not said. The name and the CPF of the sign-up, that
    /// `Profile::restore` shows before the first save, were not said by the person.
    pub fn of(profile: &Profile) -> Option<Self> {
        let identification = said_identification(profile)?;
        let creci = profile.creci();
        Some(Self {
            full_name: identification.full_name.clone()?,
            professional_name: identification.professional_name.clone()?,
            document: identification.document.clone()?,
            creci_number: creci.number.clone()?,
            creci_state: creci.state.clone()?,
            creci_type: creci.creci_type?,
        })
    }
}

fn said_identification(profile: &Profile) -> Option<&Identification> {
    (profile.version(ProfileStep::Identification) > 0).then(|| profile.identification())
}

/// The codes of what the person has to fill in before asking, in the order of the screen.
pub fn missing_to_ask(profile: &Profile) -> Vec<&'static str> {
    let identification = said_identification(profile);
    let creci = profile.creci();
    let allowed_type = matches!(
        creci.creci_type,
        Some(CreciType::Individual | CreciType::Company | CreciType::Secondary)
    );
    [
        (
            "full_name",
            identification.is_some_and(|said| said.full_name.is_some()),
        ),
        (
            "professional_name",
            identification.is_some_and(|said| said.professional_name.is_some()),
        ),
        (
            "document",
            identification.is_some_and(|said| said.document.is_some()),
        ),
        ("creci_number", creci.number.is_some()),
        ("creci_state", creci.state.is_some()),
        ("creci_type", allowed_type),
        ("creci_status", creci.status == Some(CreciStatus::Active)),
        ("creci_card", profile.file(ProfileFile::CreciCard).is_some()),
    ]
    .into_iter()
    .filter_map(|(code, is_there)| (!is_there).then_some(code))
    .collect()
}

/// Two numbers of the same state are the same without spaces, dots, case and the zeros on the left. The letters
/// count.
pub fn comparable_number(number: &str) -> String {
    let kept: String = number.chars().filter(|c| c.is_alphanumeric()).collect();
    kept.trim_start_matches('0').to_uppercase()
}

#[derive(Clone, PartialEq, Eq)]
pub struct Reason {
    code: CreciCheckReason,
    message: Option<String>,
}

impl Reason {
    pub fn new(
        decision: CreciCheckDecision,
        code: CreciCheckReason,
        message: Option<String>,
    ) -> Result<Self, UseCaseError> {
        let serves = match decision {
            CreciCheckDecision::Approved => false,
            CreciCheckDecision::Refused => code != CreciCheckReason::Reported,
            CreciCheckDecision::Suspended => code != CreciCheckReason::CardUnreadable,
        };
        if !serves {
            return Err(UseCaseError::validation(
                "reason",
                "Escolha uma opção da lista.",
            ));
        }
        let message = message.map(|message| message.trim().to_string());
        let message = message.filter(|message| !message.is_empty());
        if code != CreciCheckReason::Other {
            return match message {
                None => Ok(Self { code, message }),
                Some(_) => Err(UseCaseError::validation(
                    "message",
                    "Este motivo não leva explicação.",
                )),
            };
        }
        let chars = message.as_ref().map_or(0, |text| text.chars().count());
        if !MESSAGE_CHARS.contains(&chars) {
            return Err(UseCaseError::validation(
                "message",
                "Explique em 10 a 300 caracteres.",
            ));
        }
        Ok(Self { code, message })
    }

    /// As it was stored: the database has the same rules.
    pub fn restore(code: CreciCheckReason, message: Option<String>) -> Self {
        Self { code, message }
    }

    pub fn code(&self) -> CreciCheckReason {
        self.code
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Outcome {
    Approved {
        source: CreciCheckSource,
        check_again_on: Date,
    },
    Refused(Reason),
    Suspended(Reason),
}

impl Outcome {
    pub fn decision(&self) -> CreciCheckDecision {
        match self {
            Self::Approved { .. } => CreciCheckDecision::Approved,
            Self::Refused(_) => CreciCheckDecision::Refused,
            Self::Suspended(_) => CreciCheckDecision::Suspended,
        }
    }

    pub fn reason(&self) -> Option<&Reason> {
        match self {
            Self::Approved { .. } => None,
            Self::Refused(reason) | Self::Suspended(reason) => Some(reason),
        }
    }

    pub fn source(&self) -> Option<CreciCheckSource> {
        match self {
            Self::Approved { source, .. } => Some(*source),
            Self::Refused(_) | Self::Suspended(_) => None,
        }
    }

    /// Whether what depends on the check goes off. A bad photo says nothing of the registration.
    pub fn bars(&self) -> bool {
        match self {
            Self::Approved { .. } => false,
            Self::Refused(reason) => reason.code != CreciCheckReason::CardUnreadable,
            Self::Suspended(_) => true,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Decision {
    pub outcome: Outcome,
    pub decided_at: OffsetDateTime,
    pub decided_by_user_id: Uuid,
}

#[derive(Clone, PartialEq, Eq)]
pub struct WaitingRequest {
    pub asked_at: OffsetDateTime,
    /// Only to know whether the photo is still the one that was there.
    pub card: StoredFile,
}

/// What whoever approves saw, against how it is now. The first two come in the request; the others are read with
/// the check locked.
pub struct Evidence {
    pub version: i64,
    pub saw_same_number: bool,
    pub same_number_now: bool,
    /// When this same person opened the card of this check, the last time that the photo reached them.
    pub card_opened_at: Option<OffsetDateTime>,
}

/// The row of one person. Every change gives back the row to be stored, one version ahead.
#[derive(Clone, PartialEq, Eq)]
pub struct CreciCheck {
    pub user_id: Uuid,
    pub data: CheckedData,
    pub waiting: Option<WaitingRequest>,
    pub decision: Option<Decision>,
    pub barred_at: Option<OffsetDateTime>,
    pub version: i64,
}

impl CreciCheck {
    /// Always against the profile of now, and never stored.
    pub fn state(&self, said: Option<&CheckedData>, card: Option<&StoredFile>) -> CreciCheckState {
        let is_same = said == Some(&self.data);
        if let Some(waiting) = &self.waiting {
            return match is_same && card == Some(&waiting.card) {
                true => CreciCheckState::Waiting,
                false => CreciCheckState::RequestChanged,
            };
        }
        match self.decision.as_ref().map(|decision| &decision.outcome) {
            Some(Outcome::Approved { .. }) if is_same => CreciCheckState::Checked,
            Some(Outcome::Approved { .. }) => CreciCheckState::DataChanged,
            Some(Outcome::Refused(_)) => CreciCheckState::Refused,
            Some(Outcome::Suspended(_)) => CreciCheckState::Suspended,
            None => CreciCheckState::NotAsked,
        }
    }

    pub fn answer(&self, said: Option<&CheckedData>) -> CreciCheckAnswer {
        let approved_at = self
            .decision
            .as_ref()
            .filter(|decision| {
                self.waiting.is_none() && matches!(decision.outcome, Outcome::Approved { .. })
            })
            .map(|decision| decision.decided_at);
        let is_same = said == Some(&self.data);
        CreciCheckAnswer::of(self.barred_at.is_some(), approved_at, is_same)
    }

    pub fn ask(
        previous: Option<Self>,
        user_id: Uuid,
        profile: &Profile,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        if let Some(field) = missing_to_ask(profile).first() {
            return Err(UseCaseError::validation(
                field,
                "Preencha para pedir a conferência.",
            ));
        }
        // Nothing is missing, so both are there.
        let (Some(data), Some(card)) = (
            CheckedData::of(profile),
            profile.file(ProfileFile::CreciCard).cloned(),
        ) else {
            return Err(UseCaseError::Internal("incomplete CRECI check".into()));
        };
        let state = previous
            .as_ref()
            .map(|previous| previous.state(Some(&data), Some(&card)));
        let already = match state {
            Some(CreciCheckState::Waiting) => Some("Você já pediu a conferência do CRECI."),
            Some(CreciCheckState::Checked) => Some("O seu CRECI já foi conferido."),
            _ => None,
        };
        if let Some(message) = already {
            return Err(UseCaseError::Refused(message.into()));
        }
        // The copy is about to take the new data, and with it goes the proof that the approval ended.
        let lost_an_approval = state == Some(CreciCheckState::DataChanged);
        let barred_at = previous.as_ref().and_then(|previous| previous.barred_at);
        let version = previous
            .as_ref()
            .map_or(1, |previous| previous.version.saturating_add(1));
        Ok(Self {
            user_id,
            data,
            waiting: Some(WaitingRequest {
                asked_at: now,
                card,
            }),
            decision: previous.and_then(|previous| previous.decision),
            barred_at: barred_at.or(lost_an_approval.then_some(now)),
            version,
        })
    }

    /// `state` is the one of now, with the profile locked. The only way back for who is barred.
    pub fn approve(
        self,
        state: CreciCheckState,
        source: CreciCheckSource,
        evidence: &Evidence,
        team_user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        self.refuse_the_own(team_user_id)?;
        if !matches!(state, CreciCheckState::Waiting | CreciCheckState::Checked)
            || evidence.version != self.version
            || evidence.saw_same_number != evidence.same_number_now
        {
            return Err(changed());
        }
        // Checking again looks only at the council.
        if let Some(waiting) = &self.waiting
            && evidence
                .card_opened_at
                .is_none_or(|opened| opened < waiting.asked_at)
        {
            return Err(UseCaseError::Refused(
                "Abra a foto da carteira antes de aprovar.".into(),
            ));
        }
        let outcome = Outcome::Approved {
            source,
            check_again_on: check_again_on(now),
        };
        Ok(Self {
            barred_at: None,
            ..self.decided(outcome, team_user_id, now)
        })
    }

    pub fn refuse(
        self,
        state: CreciCheckState,
        version: i64,
        code: CreciCheckReason,
        message: Option<String>,
        team_user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        self.refuse_the_own(team_user_id)?;
        let reason = Reason::new(CreciCheckDecision::Refused, code, message)?;
        if state != CreciCheckState::Waiting || version != self.version {
            return Err(changed());
        }
        let outcome = Outcome::Refused(reason);
        Ok(Self {
            barred_at: self.barred_at.or(outcome.bars().then_some(now)),
            ..self.decided(outcome, team_user_id, now)
        })
    }

    /// Asks nothing about the data nor the version, so that no change of the profile holds it.
    /// None when it was already suspended: neither an event nor a notice.
    pub fn suspend(
        self,
        was_ever_approved: bool,
        code: CreciCheckReason,
        message: Option<String>,
        team_user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<Self>, UseCaseError> {
        self.refuse_the_own(team_user_id)?;
        let reason = Reason::new(CreciCheckDecision::Suspended, code, message)?;
        if !was_ever_approved {
            return Err(UseCaseError::Refused(
                "Só dá para suspender quem já foi conferido.".into(),
            ));
        }
        let outcome = self.decision.as_ref().map(|decision| &decision.outcome);
        if self.waiting.is_none() && matches!(outcome, Some(Outcome::Suspended(_))) {
            return Ok(None);
        }
        Ok(Some(Self {
            barred_at: self.barred_at.or(Some(now)),
            ..self.decided(Outcome::Suspended(reason), team_user_id, now)
        }))
    }

    fn refuse_the_own(&self, team_user_id: Uuid) -> Result<(), UseCaseError> {
        match self.user_id == team_user_id {
            true => Err(own_creci()),
            false => Ok(()),
        }
    }

    fn decided(&self, outcome: Outcome, team_user_id: Uuid, now: OffsetDateTime) -> Self {
        Self {
            waiting: None,
            decision: Some(Decision {
                outcome,
                decided_at: now,
                decided_by_user_id: team_user_id,
            }),
            version: self.version.saturating_add(1),
            ..self.clone()
        }
    }
}

/// One line of the record that only grows.
#[derive(Clone, PartialEq, Eq)]
pub struct CreciCheckEvent {
    pub id: Uuid,
    /// Whose CRECI it is.
    pub user_id: Uuid,
    /// None when it was the person.
    pub team_user_id: Option<Uuid>,
    pub kind: CreciCheckEventKind,
    pub creci_number: String,
    pub creci_state: String,
    pub reason: Option<Reason>,
    pub source: Option<CreciCheckSource>,
    /// Of the text that the person read. Only of asked.
    pub consent_version: Option<i32>,
    pub session_id: Uuid,
    pub occurred_at: OffsetDateTime,
}

impl CreciCheckEvent {
    fn new(
        check: &CreciCheck,
        kind: CreciCheckEventKind,
        team_user_id: Option<Uuid>,
        session_id: Uuid,
        now: OffsetDateTime,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id: check.user_id,
            team_user_id,
            kind,
            creci_number: check.data.creci_number.clone(),
            creci_state: check.data.creci_state.clone(),
            reason: None,
            source: None,
            consent_version: None,
            session_id,
            occurred_at: now,
        }
    }

    pub fn asked(check: &CreciCheck, session_id: Uuid, now: OffsetDateTime) -> Self {
        Self {
            consent_version: Some(CONSENT_VERSION),
            ..Self::new(check, CreciCheckEventKind::Asked, None, session_id, now)
        }
    }

    pub fn card_opened(
        check: &CreciCheck,
        team_user_id: Uuid,
        session_id: Uuid,
        now: OffsetDateTime,
    ) -> Self {
        let kind = CreciCheckEventKind::CardOpened;
        Self::new(check, kind, Some(team_user_id), session_id, now)
    }

    /// The photo of that look is ready to go. With the moment of the look and not of now: a photo that took long to
    /// open would prove the card that took its place meanwhile.
    pub fn card_shown(opened: &Self) -> Self {
        Self {
            id: Uuid::now_v7(),
            kind: CreciCheckEventKind::CardShown,
            ..opened.clone()
        }
    }

    /// What `decision` says, so that the record and the row never differ.
    pub fn decided(check: &CreciCheck, decision: &Decision, session_id: Uuid) -> Self {
        let kind = match decision.outcome {
            Outcome::Approved { .. } => CreciCheckEventKind::Approved,
            Outcome::Refused(_) => CreciCheckEventKind::Refused,
            Outcome::Suspended(_) => CreciCheckEventKind::Suspended,
        };
        let team_user_id = Some(decision.decided_by_user_id);
        Self {
            reason: decision.outcome.reason().cloned(),
            source: decision.outcome.source(),
            ..Self::new(check, kind, team_user_id, session_id, decision.decided_at)
        }
    }
}

pub fn check_again_on(now: OffsetDateTime) -> Date {
    clock::business_date(now) + CHECK_AGAIN_AFTER
}

pub fn own_creci() -> UseCaseError {
    UseCaseError::Refused("É o seu CRECI. Outra pessoa da equipe precisa conferir.".into())
}

fn changed() -> UseCaseError {
    UseCaseError::Conflict("creci_check".into())
}

#[cfg(test)]
mod tests;
