use std::fmt;

use time::macros::format_description;
use time::{Date, OffsetDateTime};

use super::TERMS_VERSION;

const INVALID: &str = "must be a list like 1.0@2027-01-15,1.1@2027-06-01:notice, with new versions and dates in order";
const ONLY_TELLS: &str = ":notice";

#[derive(Debug, Clone, PartialEq, Eq)]
struct TermsVersion {
    number: String,
    effective_on: Date,
    only_tells: bool,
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
pub struct TermsNotice {
    pub version: String,
    pub effective_on: Date,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsAnnouncement {
    pub version: String,
    pub effective_on: Date,
    pub covered_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsAcceptance {
    pub version: String,
    pub accepted_at: OffsetDateTime,
}

/// As it is written in the panel.
impl fmt::Display for TermsSchedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.versions.is_empty() {
            return f.write_str("none");
        }
        for (index, version) in self.versions.iter().enumerate() {
            let comma = if index > 0 { "," } else { "" };
            let ending = if version.only_tells { ONLY_TELLS } else { "" };
            let (number, day) = (&version.number, version.effective_on);
            write!(f, "{comma}{number}@{day}{ending}")?;
        }
        Ok(())
    }
}

impl TermsSchedule {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let mut versions: Vec<TermsVersion> = Vec::new();
        if value.is_empty() {
            return Ok(Self { versions });
        }
        for item in value.split(',') {
            let (number, date) = item.split_once('@').ok_or(INVALID)?;
            let (date, only_tells) = match date.strip_suffix(ONLY_TELLS) {
                Some(date) => (date, true),
                None => (date, false),
            };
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
                only_tells,
            });
        }
        Ok(Self { versions })
    }

    pub fn is_empty(&self) -> bool {
        self.versions.is_empty()
    }

    pub fn asks_for_acceptance(&self, today: Date) -> bool {
        self.versions
            .iter()
            .find(|version| !version.only_tells)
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
        let mut missing = self.versions.iter().skip(next);
        let missing = missing.find(|version| !version.only_tells)?;
        Some(PendingTerms {
            version: self.latest()?.to_string(),
            effective_on: missing.effective_on,
            is_outdated: missing.effective_on <= today,
        })
    }

    pub fn notices(&self, today: Date) -> impl DoubleEndedIterator<Item = TermsNotice> {
        self.versions
            .iter()
            .filter(move |version| version.only_tells && version.effective_on <= today)
            .map(|version| TermsNotice {
                version: version.number.clone(),
                effective_on: version.effective_on,
            })
    }

    pub fn unseen_notice(&self, known: &[String], today: Date) -> Option<TermsNotice> {
        let last_known = self
            .versions
            .iter()
            .rfind(|version| known.contains(&version.number))
            .map(|version| version.effective_on);
        self.notices(today)
            .next_back()
            .filter(|notice| last_known.is_none_or(|known| known < notice.effective_on))
    }

    pub fn announced(&self, today: Date) -> Vec<TermsAnnouncement> {
        let versions = self.versions.iter().enumerate();
        versions
            .filter(|(_, version)| !version.only_tells && version.effective_on > today)
            .map(|(index, version)| TermsAnnouncement {
                version: version.number.clone(),
                effective_on: version.effective_on,
                covered_by: self
                    .versions
                    .iter()
                    .skip(index)
                    .map(|later| later.number.clone())
                    .collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn only_a_list_of_new_versions_in_order_is_a_schedule() {
        for valid in [
            "",
            "1.0@2027-01-15",
            "1.0@2027-01-15,1.1@2027-06-01",
            "1.0@2027-01-15:notice,1.1@2027-06-01",
        ] {
            let schedule = TermsSchedule::parse(valid).unwrap();
            let shown = if valid.is_empty() { "none" } else { valid };
            assert_eq!(schedule.to_string(), shown);
        }
        for invalid in [
            " ",
            "1.0",
            "1.0@",
            "@2027-01-15",
            "1.0@15/01/2027",
            "1.0@2027-02-30",
            "1.0@2027-01-15:",
            "1.0@2027-01-15:aviso",
            "1.0:notice@2027-01-15",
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
    fn a_version_that_only_tells_is_shown_from_its_date_and_never_required() {
        let schedule = TermsSchedule::parse(
            "1.0@2027-01-15:notice,1.1@2027-03-01,1.2@2027-06-01:notice,1.3@2027-07-01:notice",
        )
        .unwrap();
        let known = |versions: &[&str]| -> Vec<String> {
            versions.iter().map(|one| one.to_string()).collect()
        };
        let notice = |versions: &[&str], today| {
            let notice = schedule.unseen_notice(&known(versions), today);
            notice.map(|notice| notice.version)
        };
        let [before, first, second, third] = [
            date!(2027 - 01 - 14),
            date!(2027 - 01 - 15),
            date!(2027 - 06 - 01),
            date!(2027 - 07 - 01),
        ];
        assert_eq!(notice(&["0.1"], before), None);
        assert_eq!(notice(&["0.1"], first).as_deref(), Some("1.0"));
        assert_eq!(notice(&["0.1", "1.0"], first), None);
        assert_eq!(notice(&["1.1"], first), None);
        assert_eq!(notice(&["1.1"], second).as_deref(), Some("1.2"));
        assert_eq!(notice(&["1.1"], third).as_deref(), Some("1.3"));
        assert_eq!(notice(&["1.1", "1.2"], third).as_deref(), Some("1.3"));
        assert_eq!(notice(&["1.1", "1.3"], third), None);

        assert!(!schedule.asks_for_acceptance(first));
        assert!(schedule.asks_for_acceptance(second));
        let pending = schedule.pending(&known(&["0.1"]), first).unwrap();
        assert_eq!(pending.effective_on, date!(2027 - 03 - 01));
        assert!(!pending.is_outdated);
        assert_eq!(schedule.pending(&known(&["1.1"]), third), None);
        assert_eq!(schedule.in_force(first), "1.0");
    }

    #[test]
    fn only_what_asks_for_acceptance_is_announced_and_only_before_its_date() {
        let schedule =
            TermsSchedule::parse("1.0@2027-01-15,1.1@2027-03-01:notice,1.2@2027-06-01").unwrap();
        let announced = |today| {
            let announced = schedule.announced(today).into_iter();
            announced
                .map(|one| (one.version, one.covered_by.join(" ")))
                .collect::<Vec<_>>()
        };
        let first = ("1.0".to_string(), "1.0 1.1 1.2".to_string());
        let second = ("1.2".to_string(), "1.2".to_string());
        assert_eq!(announced(date!(2027 - 01 - 14)), [first, second.clone()]);
        assert_eq!(announced(date!(2027 - 01 - 15)), [second]);
        assert!(announced(date!(2027 - 06 - 01)).is_empty());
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
