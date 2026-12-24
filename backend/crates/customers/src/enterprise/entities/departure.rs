use shared_kernel::clock;
use time::{Date, Duration, OffsetDateTime};

use super::DataBlock;
use crate::enterprise::value_objects::{DocumentKind, StageKind};

/// Taken by the spec, criteria 42 and 76. Nothing else repeats this number for a departure.
const DAYS_BEFORE_THE_DEPARTURE: i64 = 30;

/// Whether it happened in the last 30 days, which is what a departure looks at.
pub fn still_counts(at: OffsetDateTime, today: Date) -> bool {
    clock::business_date(at) >= today - Duration::days(DAYS_BEFORE_THE_DEPARTURE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoldReason {
    Proposal,
    Documentation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContestReason {
    Lost,
    LeftDocumentation,
}

impl ContestReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lost => "lost",
            Self::LeftDocumentation => "left_documentation",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Lost, Self::LeftDocumentation]
            .into_iter()
            .find(|reason| reason.as_str() == value)
    }
}

/// A hold fact of who leaves. The facts of anyone else say nothing about this departure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldFact {
    pub reason: HoldReason,
    pub recorded_at: OffsetDateTime,
    pub ended_at: Option<OffsetDateTime>,
    pub was_ended_by_the_broker: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealAtDeparture {
    pub stage: StageKind,
    pub is_removed: bool,
    pub is_main_customer_of_the_broker: bool,
    pub facts: Vec<HoldFact>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DealFate {
    Goes,
    /// One fact of each reason, the first recorded.
    Held(Vec<HoldFact>),
    /// The agency keeps the record. The broker keeps the property and the date.
    StaysClosed,
    StaysOfTheAgency,
    /// Already out of every list, and nothing holds it.
    Removed,
}

impl DealAtDeparture {
    pub fn fate(&self, today: Date) -> DealFate {
        if self.stage == StageKind::Closed {
            return DealFate::StaysClosed;
        }
        let is_in_progress = !self.is_removed && self.stage != StageKind::Lost;
        let mut holding: Vec<_> = self
            .facts
            .iter()
            .filter(|fact| match fact.ended_at {
                None => is_in_progress,
                Some(at) => fact.was_ended_by_the_broker && still_counts(at, today),
            })
            .copied()
            .collect();
        // A live fact comes before one that ended: it is the one that still says why.
        holding.sort_by_key(|fact| (fact.reason, fact.ended_at.is_some(), fact.recorded_at));
        holding.dedup_by_key(|fact| fact.reason);
        match (holding.is_empty(), self.is_removed) {
            (false, _) => DealFate::Held(holding),
            (true, true) => DealFate::Removed,
            (true, false) if self.is_main_customer_of_the_broker => DealFate::Goes,
            (true, false) => DealFate::StaysOfTheAgency,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StayReason {
    RecordedByTheAgency,
    ClosedDeal,
    Contract,
    /// The deal also has someone who is not a customer of the broker.
    NamesSomeoneElse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFate {
    /// The value of today. The date says that the agency changed it more than 30 days ago.
    Goes {
        changed_on: Option<Date>,
    },
    /// The agency changed it a short time ago: the value of the broker goes, with this date.
    GoesAsTheBrokerRecorded {
        changed_on: Date,
    },
    Stays(StayReason),
}

/// The data fact of who leaves about one block, or none when only others recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockAtDeparture {
    pub block: DataBlock,
    pub has_fact: bool,
    pub replaced_at: Option<OffsetDateTime>,
    pub has_kept_value: bool,
}

impl BlockAtDeparture {
    pub fn fate(&self, today: Date) -> BlockFate {
        if !self.has_fact && !self.block.always_goes() {
            return BlockFate::Stays(StayReason::RecordedByTheAgency);
        }
        match self.replaced_at {
            Some(at) if self.has_kept_value && still_counts(at, today) => {
                BlockFate::GoesAsTheBrokerRecorded {
                    changed_on: clock::business_date(at),
                }
            }
            replaced_at => BlockFate::Goes {
                changed_on: replaced_at.map(clock::business_date),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileAtDeparture {
    pub kind: DocumentKind,
    pub was_sent_by_the_broker: bool,
    pub names_a_customer_of_the_broker: bool,
    pub deal: Option<DealOfFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DealOfFile {
    pub is_closed: bool,
    pub has_someone_left_out: bool,
}

impl FileAtDeparture {
    /// None: it goes.
    pub fn stays(&self) -> Option<StayReason> {
        if self.kind == DocumentKind::Contract {
            return Some(StayReason::Contract);
        }
        if !self.was_sent_by_the_broker {
            return Some(StayReason::RecordedByTheAgency);
        }
        let deal = self.deal?;
        let is_personal = match self.kind {
            DocumentKind::Identity
            | DocumentKind::Cpf
            | DocumentKind::ProofOfAddress
            | DocumentKind::ProofOfIncome
            | DocumentKind::MaritalStatus => true,
            DocumentKind::Contract | DocumentKind::Other => false,
        };
        let may_go = is_personal && self.names_a_customer_of_the_broker;
        match deal {
            _ if may_go => None,
            DealOfFile {
                is_closed: true, ..
            } => Some(StayReason::ClosedDeal),
            DealOfFile {
                has_someone_left_out,
                ..
            } => has_someone_left_out.then_some(StayReason::NamesSomeoneElse),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const TODAY: Date = date!(2026 - 12 - 23);
    const DAY_30: OffsetDateTime = datetime!(2026-11-23 00:00 -3);
    const DAY_31: OffsetDateTime = datetime!(2026-11-22 23:59 -3);

    fn fact(ended_at: Option<OffsetDateTime>, was_ended_by_the_broker: bool) -> HoldFact {
        HoldFact {
            reason: HoldReason::Proposal,
            recorded_at: DAY_31,
            ended_at,
            was_ended_by_the_broker,
        }
    }

    fn deal(stage: StageKind, facts: Vec<HoldFact>) -> DealAtDeparture {
        DealAtDeparture {
            stage,
            is_removed: false,
            is_main_customer_of_the_broker: true,
            facts,
        }
    }

    #[test]
    fn a_live_fact_or_one_the_broker_ended_a_short_time_ago_holds_the_deal() {
        use StageKind::{Closed, Documentation, Lost, Open};
        for (stage, ended_at, by_the_broker, otherwise) in [
            (Open, None, false, None),
            (Documentation, None, false, None),
            (Lost, None, false, Some(DealFate::Goes)),
            (Lost, Some(DAY_30), true, None),
            (Lost, Some(DAY_31), true, Some(DealFate::Goes)),
            (Open, Some(DAY_30), true, None),
            (Open, Some(DAY_30), false, Some(DealFate::Goes)),
            (Closed, None, false, Some(DealFate::StaysClosed)),
        ] {
            let fact = fact(ended_at, by_the_broker);
            let expected = otherwise.unwrap_or(DealFate::Held(vec![fact]));
            let deal = deal(stage, vec![fact]);
            assert_eq!(
                deal.fate(TODAY),
                expected,
                "{stage:?} {ended_at:?} {by_the_broker}"
            );
        }
    }

    #[test]
    fn a_removed_deal_and_one_of_the_agency_are_only_held_by_a_fact() {
        let mut removed = deal(StageKind::Open, vec![fact(None, false)]);
        removed.is_removed = true;
        assert_eq!(removed.fate(TODAY), DealFate::Removed);
        removed.facts = vec![fact(Some(DAY_30), true)];
        assert!(matches!(removed.fate(TODAY), DealFate::Held(_)));

        let mut agency = deal(StageKind::Open, vec![]);
        agency.is_main_customer_of_the_broker = false;
        assert_eq!(agency.fate(TODAY), DealFate::StaysOfTheAgency);
        let documentation = HoldFact {
            reason: HoldReason::Documentation,
            ..fact(None, false)
        };
        let live = HoldFact {
            recorded_at: DAY_30,
            ..fact(None, false)
        };
        agency.facts = vec![documentation, fact(Some(DAY_30), true), live];
        let both = vec![live, documentation];
        assert_eq!(agency.fate(TODAY), DealFate::Held(both));
    }

    #[test]
    fn a_block_goes_only_with_a_fact_and_with_the_value_of_the_last_30_days() {
        let block = |has_fact, replaced_at, has_kept_value| {
            BlockAtDeparture {
                block: DataBlock::Document,
                has_fact,
                replaced_at,
                has_kept_value,
            }
            .fate(TODAY)
        };
        let agency = BlockFate::Stays(StayReason::RecordedByTheAgency);
        assert_eq!(block(false, None, false), agency);
        let name = BlockAtDeparture {
            block: DataBlock::Name,
            has_fact: false,
            replaced_at: None,
            has_kept_value: false,
        };
        assert_eq!(name.fate(TODAY), BlockFate::Goes { changed_on: None });
        let goes = |changed_on| BlockFate::Goes { changed_on };
        assert_eq!(block(true, None, false), goes(None));
        assert_eq!(
            block(true, Some(DAY_30), true),
            BlockFate::GoesAsTheBrokerRecorded {
                changed_on: date!(2026 - 11 - 23)
            }
        );
        let long_ago = Some(date!(2026 - 11 - 22));
        assert_eq!(block(true, Some(DAY_31), true), goes(long_ago));
        let without_value = Some(date!(2026 - 11 - 23));
        assert_eq!(block(true, Some(DAY_30), false), goes(without_value));
    }

    #[test]
    fn a_file_goes_only_when_the_broker_sent_it_and_it_names_nobody_else() {
        use DocumentKind::{Contract, Identity, Other};
        use StayReason::{ClosedDeal, Contract as IsContract, NamesSomeoneElse};
        let shared = Some(DealOfFile {
            is_closed: false,
            has_someone_left_out: true,
        });
        let closed = Some(DealOfFile {
            is_closed: true,
            has_someone_left_out: false,
        });
        let agency = Some(StayReason::RecordedByTheAgency);
        for (kind, sent, names, deal, expected) in [
            (Identity, true, true, None, None),
            (Identity, false, true, None, agency),
            (Contract, true, true, None, Some(IsContract)),
            (Identity, true, true, shared, None),
            (Identity, true, false, shared, Some(NamesSomeoneElse)),
            (Other, true, true, shared, Some(NamesSomeoneElse)),
            (Identity, true, true, closed, None),
            (Identity, true, false, closed, Some(ClosedDeal)),
            (Other, true, true, closed, Some(ClosedDeal)),
        ] {
            let file = FileAtDeparture {
                kind,
                was_sent_by_the_broker: sent,
                names_a_customer_of_the_broker: names,
                deal,
            };
            assert_eq!(file.stays(), expected, "{kind:?} {sent} {names} {deal:?}");
        }
    }
}
