use shared_kernel::clock;
use time::{Date, Duration, OffsetDateTime, UtcOffset};
use uuid::Uuid;

macro_rules! words {
    ($name:ident { $($variant:ident = $word:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word),+
                }
            }

            pub fn parse(word: &str) -> Option<Self> {
                match word {
                    $($word => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

words!(Reason {
    Customer = "customer",
    Visit = "visit",
    Evaluation = "evaluation",
});

words!(Status {
    Open = "open",
    Released = "released",
    Refused = "refused",
    Withdrawn = "withdrawn",
    Cancelled = "cancelled",
    Ended = "ended",
});

words!(EndCause {
    Captor = "captor",
    OfferClosed = "offer_closed",
    AuthorizationOrOwner = "authorization_or_owner",
    Address = "address",
    Audience = "audience",
    Participation = "participation",
    AccountErased = "account_erased",
    Restore = "restore",
    Date = "date",
});

const DAYS_AFTER_REFUSAL: i64 = 7;

/// One row for two accounts. The numbers and the ids of accounts and members never go to an answer.
#[derive(Clone, PartialEq, Eq)]
pub struct AddressRequest {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub property_code: i32,
    pub captor_workspace_id: Uuid,
    /// `None`: that account was erased.
    pub asker_workspace_id: Option<Uuid>,
    pub asker_name: String,
    pub asker_creci: String,
    pub asker_whatsapp: Option<String>,
    pub reason: Reason,
    pub status: Status,
    pub asked_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub answered_at: Option<OffsetDateTime>,
    pub answered_by_member_id: Option<Uuid>,
    pub released_until: Option<Date>,
    pub reader_epoch: i64,
    pub captor_epoch: i64,
    pub asker_epoch: i64,
    pub ended_at: Option<OffsetDateTime>,
    pub end_cause: Option<EndCause>,
    pub version: i64,
    /// The days that the address was opened, oldest first.
    pub opened_on: Vec<Date>,
}

impl AddressRequest {
    pub fn is_live(&self) -> bool {
        matches!(self.status, Status::Open | Status::Released)
    }

    pub fn is_released(&self) -> bool {
        self.status == Status::Released
    }

    /// The last instant of its date, once it is behind. The release opens through its whole last day.
    fn ended_by_date(&self, now: OffsetDateTime) -> Option<OffsetDateTime> {
        let last = match self.status {
            Status::Open => self.expires_at,
            Status::Released => {
                let until = self.released_until?;
                let from = clock::business_date(now);
                if from <= until {
                    return None;
                }
                let days = Duration::days((from - until).whole_days());
                let last = clock::next_business_day_start(now - days) - Duration::MICROSECOND;
                last.to_offset(UtcOffset::UTC)
            }
            _ => return None,
        };
        (last <= now).then_some(last)
    }

    /// As anybody reads it at this instant: past its date it ended, also before the routine writes so.
    pub fn at(mut self, now: OffsetDateTime) -> Self {
        if let Some(last) = self.ended_by_date(now) {
            self.status = match self.status {
                Status::Open => Status::Cancelled,
                _ => Status::Ended,
            };
            self.end_cause = Some(EndCause::Date);
            self.ended_at = Some(last);
            self.asker_whatsapp = None;
        }
        self
    }

    pub fn can_ask_again_on(&self) -> Option<Date> {
        let refused_at = self.answered_at.filter(|_| self.status == Status::Refused);
        refused_at.map(|at| first_day_after_refusal(clock::business_date(at)))
    }
}

pub fn first_day_after_refusal(refused_on: Date) -> Date {
    refused_on + Duration::days(DAYS_AFTER_REFUSAL)
}

/// "GO 11111", with the J of a company.
pub fn creci_written(state: &str, number: &str, is_company: bool) -> String {
    let has_letter = number.to_uppercase().ends_with('J');
    let letter = if is_company && !has_letter { "-J" } else { "" };
    format!("{state} {number}{letter}")
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn request(status: Status) -> AddressRequest {
        AddressRequest {
            id: Uuid::now_v7(),
            offer_id: Uuid::now_v7(),
            property_code: 42,
            captor_workspace_id: Uuid::now_v7(),
            asker_workspace_id: Some(Uuid::now_v7()),
            asker_name: "Bruno Inventado".into(),
            asker_creci: "GO 11111".into(),
            asker_whatsapp: Some("+5562900000002".into()),
            reason: Reason::Visit,
            status,
            asked_at: datetime!(2026-12-27 17:05 UTC),
            expires_at: datetime!(2027-01-03 17:05 UTC),
            answered_at: Some(datetime!(2026-12-28 01:00 UTC)),
            answered_by_member_id: Some(Uuid::now_v7()),
            released_until: Some(date!(2027 - 01 - 26)),
            reader_epoch: 0,
            captor_epoch: 0,
            asker_epoch: 0,
            ended_at: None,
            end_cause: None,
            version: 1,
            opened_on: Vec::new(),
        }
    }

    /// Criterion 56, with the server in UTC.
    #[test]
    fn the_last_day_of_a_release_is_whole_in_sao_paulo() {
        let last = datetime!(2027-01-27 02:59:59.999999 UTC);
        assert!(request(Status::Released).at(last).is_live());
        for later in [Duration::MICROSECOND, Duration::days(40)] {
            let read = request(Status::Released).at(last + later);
            assert_eq!(read.status, Status::Ended);
            assert_eq!(read.end_cause, Some(EndCause::Date));
            assert_eq!(read.ended_at, Some(last));
            assert_eq!(read.asker_whatsapp, None);
        }
    }

    #[test]
    fn an_open_request_expires_at_its_instant_and_an_answered_one_does_not() {
        let expires_at = datetime!(2027-01-03 17:05 UTC);
        let before = request(Status::Open).at(expires_at - Duration::MICROSECOND);
        assert!(before.is_live() && before.asker_whatsapp.is_some());
        let read = request(Status::Open).at(expires_at);
        assert_eq!(read.status, Status::Cancelled);
        assert_eq!(read.ended_at, Some(expires_at));
        let refused = request(Status::Refused).at(expires_at);
        assert_eq!((refused.status, refused.end_cause), (Status::Refused, None));
    }

    #[test]
    fn a_refusal_counts_seven_days_from_its_day_in_sao_paulo() {
        let day = request(Status::Refused).can_ask_again_on();
        assert_eq!(day, Some(date!(2027 - 01 - 03)));
        assert_eq!(request(Status::Released).can_ask_again_on(), None);
    }

    #[test]
    fn the_creci_of_a_company_has_its_letter_once() {
        assert_eq!(creci_written("GO", "11111", false), "GO 11111");
        assert_eq!(creci_written("GO", "11111", true), "GO 11111-J");
        assert_eq!(creci_written("GO", "11111-j", true), "GO 11111-j");
    }
}
