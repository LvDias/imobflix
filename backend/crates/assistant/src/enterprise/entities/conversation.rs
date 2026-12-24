use std::collections::BTreeMap;

use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// `anonymized_at` is when the request came, and the data is gone only at the commit.
const ANONYMIZATION_SLACK: Duration = Duration::minutes(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecordKind {
    Contact,
    Deal,
    Book,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkedRecord {
    pub kind: RecordKind,
    pub id: Uuid,
    /// When the call that read it began, not when it was linked.
    pub read_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConversationStatus {
    Open,
    PersonalBooksOff,
    Anonymized,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    Person,
    Assistant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: Uuid,
    pub author: Author,
    pub body: String,
    pub created_at: OffsetDateTime,
    pub links: Vec<ScreenLink>,
    /// A contact or an address in the text did not come from a field of a record.
    pub has_outside_contact: bool,
    /// The person stopped the answer, and `body` is what had been shown.
    pub is_interrupted: bool,
    /// The question of an answer. Two asked at the same time may be stored before either answer.
    pub answer_to: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLink {
    pub label: String,
    pub href: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub last_message_at: OffsetDateTime,
    pub records: Vec<LinkedRecord>,
}

impl Message {
    pub fn new(author: Author, body: impl Into<String>, created_at: OffsetDateTime) -> Self {
        Self {
            id: Uuid::now_v7(),
            author,
            body: body.into(),
            created_at,
            links: Vec::new(),
            has_outside_contact: false,
            is_interrupted: false,
            answer_to: None,
        }
    }
}

impl RecordKind {
    pub const ALL: [Self; 3] = [Self::Contact, Self::Deal, Self::Book];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::Deal => "deal",
            Self::Book => "book",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

impl LinkedRecord {
    /// Whether the conversation may hold data that an anonymization erased after it was read.
    pub fn holds_erased_data(&self, last_anonymized: Option<OffsetDateTime>) -> bool {
        last_anonymized.is_some_and(|at| at > self.read_at - ANONYMIZATION_SLACK)
    }
}

impl Author {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Assistant => "assistant",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Person, Self::Assistant]
            .into_iter()
            .find(|author| author.as_str() == value)
    }
}

impl ConversationStatus {
    /// The most closed record decides. A record without an answer counts as lost.
    pub fn of(records: &[LinkedRecord], answers: &BTreeMap<LinkedRecord, Self>) -> Self {
        let status_of =
            |record: &LinkedRecord| answers.get(record).copied().unwrap_or(Self::Unavailable);
        records.iter().map(status_of).max().unwrap_or(Self::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_closed_record_decides_and_silence_closes() {
        use ConversationStatus::{Anonymized, Open, PersonalBooksOff, Unavailable};
        let records = RecordKind::ALL.map(|kind| LinkedRecord {
            kind,
            id: Uuid::nil(),
            read_at: OffsetDateTime::UNIX_EPOCH,
        });
        let of = |statuses: &[ConversationStatus]| {
            let answers: BTreeMap<_, _> =
                records.into_iter().zip(statuses.iter().copied()).collect();
            ConversationStatus::of(&records, &answers)
        };
        assert_eq!(ConversationStatus::of(&[], &BTreeMap::new()), Open);
        assert_eq!(of(&[Open, Open, Open]), Open);
        assert_eq!(of(&[Open, PersonalBooksOff, Open]), PersonalBooksOff);
        assert_eq!(of(&[Open, Anonymized, PersonalBooksOff]), Anonymized);
        assert_eq!(of(&[Unavailable, Anonymized, Open]), Unavailable);
        assert_eq!(of(&[Open, Open]), Unavailable);
    }

    #[test]
    fn only_what_was_read_before_an_anonymization_is_outdated() {
        let read_at = OffsetDateTime::UNIX_EPOCH;
        let record = LinkedRecord {
            kind: RecordKind::Deal,
            id: Uuid::nil(),
            read_at,
        };
        assert!(!record.holds_erased_data(None));
        for (minutes, outdated) in [(-60, false), (-5, false), (-4, true), (0, true), (60, true)] {
            let at = read_at + Duration::minutes(minutes);
            assert_eq!(record.holds_erased_data(Some(at)), outdated, "{minutes}");
        }
    }
}
