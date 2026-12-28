use time::{Date, Duration, OffsetDateTime};

use super::{MarketingConsent, PersonEvent, Session, TermsAcceptance};
use crate::enterprise::value_objects::{
    ContactChannel, CreciCheckDecision, CreciCheckEventKind, CreciCheckReason, CreciCheckSource,
    CreciType, Document, Role, WorkspaceKind,
};

/// How long the address before a change still hears about a copy of the data.
pub const PREVIOUS_EMAIL_LIFETIME: Duration = Duration::days(7);

/// The wait, without two steps, after the password was recovered or the e-mail or phone changed.
pub const DATA_COPY_WAIT: Duration = Duration::DAY;

pub struct OwnRegistration {
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<OffsetDateTime>,
    pub phone: String,
    pub phone_verified_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub marketing_consent: Option<MarketingConsent>,
    pub marketing_revoked_at: Option<OffsetDateTime>,
}

pub struct OwnAccount {
    pub name: String,
    pub kind: WorkspaceKind,
    pub role: Role,
    pub finance_granted: bool,
    pub joined_at: OffsetDateTime,
    /// Only of an individual account that the person owns.
    pub holder_document: Option<Document>,
}

pub struct LeftAccount {
    pub name: String,
    pub joined_at: OffsetDateTime,
    pub left_at: OffsetDateTime,
}

pub struct OwnRuleAcceptance {
    pub agency_name: String,
    pub text_version: i16,
    pub hold_days: i16,
    pub accepted_at: OffsetDateTime,
}

pub struct OwnContactChange {
    pub channel: ContactChannel,
    pub address: String,
    pub created_at: OffsetDateTime,
}

pub struct OwnSession {
    pub session: Session,
    pub started_at: OffsetDateTime,
    /// With the site closed.
    pub gets_reminders: bool,
}

pub struct OwnDashboard {
    pub account_name: String,
    pub name: String,
    /// The title and the formula of each card.
    pub cards: Vec<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Never who of our team did it, nor in which session.
pub struct OwnCreciCheck {
    pub full_name: String,
    pub professional_name: String,
    pub document: Document,
    pub creci_number: String,
    pub creci_state: String,
    pub creci_type: CreciType,
    pub asked_at: Option<OffsetDateTime>,
    pub decision: Option<CreciCheckDecision>,
    pub reason: Option<CreciCheckReason>,
    pub message: Option<String>,
    pub source: Option<CreciCheckSource>,
    pub decided_at: Option<OffsetDateTime>,
    pub check_again_on: Option<Date>,
    pub barred_at: Option<OffsetDateTime>,
    pub events: Vec<OwnCreciCheckEvent>,
}

pub struct OwnCreciCheckEvent {
    pub kind: CreciCheckEventKind,
    pub creci_number: String,
    pub creci_state: String,
    pub reason: Option<CreciCheckReason>,
    pub message: Option<String>,
    pub source: Option<CreciCheckSource>,
    pub occurred_at: OffsetDateTime,
}

pub enum OwnValue {
    Text(Option<String>),
    Moment(Option<OffsetDateTime>),
    /// The code, for the JSON, and the words, for the page.
    Coded(Option<(&'static str, &'static str)>),
    Days(Vec<Date>),
}

pub struct OwnField {
    pub key: &'static str,
    pub label: &'static str,
    pub value: OwnValue,
}

/// Of another module, with a list of records.
pub struct OwnSection {
    pub key: &'static str,
    pub title: &'static str,
    pub records: Vec<Vec<OwnField>>,
}

pub struct OwnData {
    pub registration: OwnRegistration,
    pub accounts: Vec<OwnAccount>,
    pub left_accounts: Vec<LeftAccount>,
    pub terms_acceptances: Vec<TermsAcceptance>,
    pub rule_acceptances: Vec<OwnRuleAcceptance>,
    pub contact_changes: Vec<OwnContactChange>,
    pub sessions: Vec<OwnSession>,
    pub events: Vec<PersonEvent>,
    pub dashboards: Vec<OwnDashboard>,
    pub creci_check: Option<OwnCreciCheck>,
    /// `None` for who never turned it on.
    pub morning_email: Option<bool>,
    pub of_other_modules: Vec<OwnSection>,
}
