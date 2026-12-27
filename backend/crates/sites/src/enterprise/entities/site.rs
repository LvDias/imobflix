use shared_kernel::{UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::Template;
use crate::enterprise::value_objects::{Accent, Look, SiteAddress, WhatsApp};

const MAX_ADDRESS_CHANGES: u32 = 5;
const CHANGES_ARE_COUNTED_FOR: Duration = Duration::days(365);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortraitSize {
    pub width: u32,
    pub height: u32,
}

/// The copies made for the site. `source` is the photo of the profile that they came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portrait {
    pub key: Uuid,
    pub source: String,
    pub sizes: Vec<PortraitSize>,
}

impl Portrait {
    pub const FOLDER: &str = "site-portraits";

    pub fn file(&self, width: u32) -> Option<String> {
        let has_it = self.sizes.iter().any(|size| size.width == width);
        has_it.then(|| Self::file_of(self.key, width))
    }

    pub fn file_of(key: Uuid, width: u32) -> String {
        format!("{}/{key}/{width}.webp", Self::FOLDER)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffReason {
    Broker,
    /// The backup went back in time, and the broker checks the site before it is on again.
    Restore,
}

impl OffReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Broker => "broker",
            Self::Restore => "restore",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Broker, Self::Restore]
            .into_iter()
            .find(|one| one.as_str() == value)
    }
}

/// Kept once, with the colour of that time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviousLook {
    pub look: Look,
    pub accent: Accent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Whose profile it shows.
    pub user_id: Uuid,
    /// Zero: nothing was saved yet.
    pub version: i64,
    pub is_on: bool,
    pub address: Option<SiteAddress>,
    pub address_changes: Vec<OffsetDateTime>,
    pub headline: Option<String>,
    pub accent: Accent,
    pub look: Look,
    /// The one that was saved is of a later version of the product, or broken: `look` is the first ready one in its place.
    pub is_look_unreadable: bool,
    pub previous_look: Option<PreviousLook>,
    pub is_previous_look_unreadable: bool,
    pub whatsapp: Option<WhatsApp>,
    pub portrait: Option<Portrait>,
    pub turned_on_at: Option<OffsetDateTime>,
    /// None in one that is on or was never on.
    pub off_reason: Option<OffReason>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Site {
    pub fn not_saved(workspace_id: Uuid, user_id: Uuid, now: OffsetDateTime) -> Self {
        Self {
            id: Uuid::now_v7(),
            workspace_id,
            user_id,
            version: 0,
            is_on: false,
            address: None,
            address_changes: Vec::new(),
            headline: None,
            accent: Accent::default(),
            look: Look::default(),
            is_look_unreadable: false,
            previous_look: None,
            is_previous_look_unreadable: false,
            whatsapp: None,
            portrait: None,
            turned_on_at: None,
            off_reason: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn require_version(&self, version: i64) -> Result<(), UseCaseError> {
        if self.version == version {
            Ok(())
        } else {
            Err(UseCaseError::Conflict("site".into()))
        }
    }

    pub fn next_version(self, now: OffsetDateTime) -> Self {
        Self {
            version: self.version + 1,
            updated_at: now,
            ..self
        }
    }

    pub fn turned(self, is_on: bool, now: OffsetDateTime) -> Self {
        let off_reason = match (self.is_on, is_on) {
            (_, true) => None,
            (true, false) => Some(OffReason::Broker),
            (false, false) => self.off_reason,
        };
        Self {
            off_reason,
            is_on,
            turned_on_at: is_on.then_some(self.turned_on_at.unwrap_or(now)),
            ..self
        }
    }

    /// With the colour that it has. The same look again keeps the one before it.
    pub fn with_look(self, look: Look) -> Self {
        if self.look == look {
            return self;
        }
        let accent = self.accent;
        self.change_look(PreviousLook { look, accent })
    }

    /// With its own colour.
    pub fn with_template(self, template: &Template) -> Self {
        if (&self.look, self.accent) == (&template.look, template.accent) {
            return self;
        }
        self.change_look(PreviousLook {
            look: template.look.clone(),
            accent: template.accent,
        })
    }

    /// The two change places, so that it may be undone too. `None` without one before.
    pub fn with_look_undone(self) -> Option<Self> {
        let previous = self.previous_look.clone()?;
        Some(self.change_look(previous))
    }

    fn change_look(self, to: PreviousLook) -> Self {
        Self {
            previous_look: Some(PreviousLook {
                look: self.look,
                accent: self.accent,
            }),
            is_previous_look_unreadable: false,
            look: to.look,
            is_look_unreadable: false,
            accent: to.accent,
            ..self
        }
    }

    /// The first choice is not a change.
    pub fn moved_to(self, address: SiteAddress, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        if self.address.as_ref() == Some(&address) {
            return Ok(self);
        }
        let mut address_changes = self.counted_changes(now);
        if self.address.is_some() {
            if let Some(next) = self.next_address_change_on(now) {
                return Err(UseCaseError::Refused(format!(
                    "Você já mudou o endereço 5 vezes nos últimos 12 meses. Vai poder mudar de novo em {:02}/{:02}/{}.",
                    next.day(),
                    u8::from(next.month()),
                    next.year(),
                )));
            }
            address_changes.push(now);
        }
        Ok(Self {
            address: Some(address),
            address_changes,
            ..self
        })
    }

    pub fn address_changes_left(&self, now: OffsetDateTime) -> u32 {
        let counted = u32::try_from(self.counted_changes(now).len());
        MAX_ADDRESS_CHANGES.saturating_sub(counted.unwrap_or(u32::MAX))
    }

    /// Only with none left.
    pub fn next_address_change_on(&self, now: OffsetDateTime) -> Option<Date> {
        let is_over = self.address_changes_left(now) == 0;
        let counted = self.counted_changes(now);
        counted
            .first()
            .filter(|_| is_over)
            .map(|change| leaves_the_count_on(*change))
    }

    fn counted_changes(&self, now: OffsetDateTime) -> Vec<OffsetDateTime> {
        let today = clock::business_date(now);
        let changes = self.address_changes.iter().copied();
        changes
            .filter(|change| leaves_the_count_on(*change) > today)
            .collect()
    }
}

fn leaves_the_count_on(change: OffsetDateTime) -> Date {
    clock::business_date(change) + CHANGES_ARE_COUNTED_FOR
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const START: OffsetDateTime = datetime!(2026-01-10 12:00 UTC);

    fn site() -> Site {
        Site::not_saved(Uuid::now_v7(), Uuid::now_v7(), START)
    }

    fn address(text: &str) -> SiteAddress {
        SiteAddress::parse(text).unwrap()
    }

    #[test]
    fn an_address_changes_up_to_5_times_in_365_days() {
        let mut site = site().moved_to(address("primeiro"), START).unwrap();
        assert_eq!(site.address_changes_left(START), 5);
        for number in 1..=5 {
            let at = START + Duration::days(number);
            assert_eq!(site.next_address_change_on(at), None);
            site = site
                .moved_to(address(&format!("nome-{number}")), at)
                .unwrap();
        }
        let day_before = datetime!(2027-01-11 02:59 UTC);
        let same_day = datetime!(2027-01-11 03:00 UTC);
        assert_eq!(site.address_changes_left(day_before), 0);
        assert_eq!(
            site.next_address_change_on(day_before),
            Some(date!(2027 - 01 - 11))
        );
        let refused = site.clone().moved_to(address("primeiro"), day_before);
        let refused = refused.unwrap_err().body().error;
        assert_eq!(refused.code, "refused");
        assert!(refused.message.ends_with("11/01/2027."), "{refused:?}");
        let same = site.clone().moved_to(address("nome-5"), day_before);
        assert_eq!(same.unwrap(), site);

        assert_eq!(site.address_changes_left(same_day), 1);
        let back = site.moved_to(address("primeiro"), same_day).unwrap();
        assert_eq!(back.address_changes.len(), 5);
        assert_eq!(back.address_changes_left(same_day), 0);
    }

    #[test]
    fn turning_on_again_keeps_the_first_time_and_off_forgets_it() {
        let later = START + Duration::DAY;
        let on = site().turned(true, START);
        assert_eq!(on.clone().turned(true, later).turned_on_at, Some(START));
        assert_eq!(on.off_reason, None);
        let off = on.turned(false, later);
        assert_eq!(
            (off.turned_on_at, off.off_reason),
            (None, Some(OffReason::Broker))
        );
    }

    #[test]
    fn what_a_restore_turned_off_says_so_until_the_broker_turns_it_on() {
        assert_eq!(site().turned(false, START).off_reason, None, "never on");
        let restored = Site {
            off_reason: Some(OffReason::Restore),
            ..site()
        };
        let still = restored.turned(false, START);
        assert_eq!(still.off_reason, Some(OffReason::Restore));
        assert_eq!(still.turned(true, START).off_reason, None);
    }
}
