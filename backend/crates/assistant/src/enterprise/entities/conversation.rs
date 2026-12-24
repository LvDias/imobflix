use time::OffsetDateTime;
use uuid::Uuid;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConversationStatus {
    Open,
    ReadOnly,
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub last_message_at: OffsetDateTime,
    pub records: Vec<LinkedRecord>,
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
    pub fn of(records: &[LinkedRecord], answers: &[(LinkedRecord, Self)]) -> Self {
        let status_of = |record: &LinkedRecord| {
            let answer = answers.iter().find(|(answered, _)| answered == record);
            answer.map_or(Self::Unavailable, |(_, status)| *status)
        };
        records.iter().map(status_of).max().unwrap_or(Self::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_closed_record_decides_and_silence_closes() {
        use ConversationStatus::{Open, ReadOnly, Unavailable};
        let records = RecordKind::ALL.map(|kind| LinkedRecord {
            kind,
            id: Uuid::nil(),
        });
        let of = |statuses: &[ConversationStatus]| {
            let answers: Vec<_> = records.into_iter().zip(statuses.iter().copied()).collect();
            ConversationStatus::of(&records, &answers)
        };
        assert_eq!(ConversationStatus::of(&[], &[]), Open);
        assert_eq!(of(&[Open, Open, Open]), Open);
        assert_eq!(of(&[Open, ReadOnly, Open]), ReadOnly);
        assert_eq!(of(&[Unavailable, ReadOnly, Open]), Unavailable);
        assert_eq!(of(&[Open, Open]), Unavailable);
    }
}
