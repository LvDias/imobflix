use time::macros::format_description;
use time::{Date, OffsetDateTime};

use super::TERMS_VERSION;

const INVALID: &str =
    "must be a list like 1.0@2027-01-15,1.1@2027-06-01, with new versions and dates in order";

#[derive(Debug, Clone, PartialEq, Eq)]
struct TermsVersion {
    number: String,
    effective_on: Date,
}

#[derive(Debug, Clone, Default)]
pub struct TermsSchedule {
    versions: Vec<TermsVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTerms {
    pub version: String,
    pub effective_on: Date,
    pub is_outdated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsAcceptance {
    pub version: String,
    pub accepted_at: OffsetDateTime,
}

impl TermsSchedule {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let mut versions: Vec<TermsVersion> = Vec::new();
        if value.is_empty() {
            return Ok(Self { versions });
        }
        for item in value.split(',') {
            let (number, date) = item.split_once('@').ok_or(INVALID)?;
            let effective_on = Date::parse(date, format_description!("[year]-[month]-[day]"))
                .map_err(|_| INVALID)?;
            let is_number = number.len() <= 20
                && number.split('.').all(|part| {
                    !part.is_empty() && part.chars().all(|digit| digit.is_ascii_digit())
                });
            let is_new =
                number != TERMS_VERSION && versions.iter().all(|version| version.number != number);
            let is_later = versions
                .last()
                .is_none_or(|version| version.effective_on < effective_on);
            if !(is_number && is_new && is_later) {
                return Err(INVALID);
            }
            versions.push(TermsVersion {
                number: number.to_string(),
                effective_on,
            });
        }
        Ok(Self { versions })
    }

    pub fn is_empty(&self) -> bool {
        self.versions.is_empty()
    }

    pub fn asks_for_acceptance(&self, today: Date) -> bool {
        self.versions
            .first()
            .is_some_and(|version| version.effective_on <= today)
    }

    pub fn in_force(&self, today: Date) -> &str {
        self.versions
            .iter()
            .rev()
            .find(|version| version.effective_on <= today)
            .map_or(TERMS_VERSION, |version| &version.number)
    }

    pub fn latest(&self) -> Option<&str> {
        self.versions.last().map(|version| version.number.as_str())
    }

    pub fn pending(&self, accepted: &[String], today: Date) -> Option<PendingTerms> {
        let next = self
            .versions
            .iter()
            .rposition(|version| accepted.contains(&version.number))
            .map_or(0, |last| last + 1);
        let missing = self.versions.get(next)?;
        Some(PendingTerms {
            version: self.latest()?.to_string(),
            effective_on: missing.effective_on,
            is_outdated: missing.effective_on <= today,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn only_a_list_of_new_versions_in_order_is_a_schedule() {
        for valid in ["", "1.0@2027-01-15", "1.0@2027-01-15,1.1@2027-06-01"] {
            assert!(TermsSchedule::parse(valid).is_ok(), "{valid}");
        }
        for invalid in [
            " ",
            "1.0",
            "1.0@",
            "@2027-01-15",
            "1.0@15/01/2027",
            "1.0@2027-02-30",
            "0.1@2027-01-15",
            "nova@2027-01-15",
            "1.@2027-01-15",
            "1.0@2027-01-15,",
            "1.0@2027-01-15, 1.1@2027-06-01",
            "1.0@2027-01-15,1.0@2027-06-01",
            "1.0@2027-01-15,1.1@2027-01-15",
            "1.0@2027-06-01,1.1@2027-01-15",
        ] {
            assert!(TermsSchedule::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn a_version_is_asked_from_the_announcement_and_required_from_its_date() {
        let schedule = TermsSchedule::parse("1.0@2027-01-15,1.1@2027-06-01").unwrap();
        let [before, on_the_day, later] = [
            date!(2027 - 01 - 14),
            date!(2027 - 01 - 15),
            date!(2027 - 06 - 01),
        ];
        let pending = |accepted: &[&str], today| {
            let accepted: Vec<String> = accepted.iter().map(|one| one.to_string()).collect();
            let pending = schedule.pending(&accepted, today);
            pending.map(|pending| {
                assert_eq!(pending.version, "1.1");
                (pending.effective_on, pending.is_outdated)
            })
        };

        for accepted in [&[][..], &["0.1"]] {
            assert_eq!(pending(accepted, before), Some((on_the_day, false)));
            assert_eq!(pending(accepted, on_the_day), Some((on_the_day, true)));
        }
        assert_eq!(pending(&["0.1", "1.0"], on_the_day), Some((later, false)));
        assert_eq!(pending(&["0.1", "1.0"], later), Some((later, true)));
        assert_eq!(pending(&["0.1", "1.1"], before), None);
        assert_eq!(pending(&["1.1"], later), None);

        assert_eq!(schedule.in_force(before), "0.1");
        assert_eq!(schedule.in_force(on_the_day), "1.0");
        assert_eq!(schedule.in_force(later), "1.1");
        assert!(!schedule.asks_for_acceptance(before));
        assert!(schedule.asks_for_acceptance(on_the_day));
    }

    #[test]
    fn without_a_schedule_nobody_is_asked() {
        let schedule = TermsSchedule::default();
        let today = date!(2027 - 01 - 15);
        assert_eq!(schedule.pending(&[], today), None);
        assert_eq!(schedule.in_force(today), "0.1");
        assert!(!schedule.asks_for_acceptance(today));
    }
}
