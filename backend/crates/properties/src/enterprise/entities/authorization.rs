use std::fmt;

use rust_decimal::Decimal;
use shared_kernel::{FileType, UseCaseError};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::document::{file_name, storage_key};
use crate::enterprise::value_objects::{AuthorizationField, PriceKind, Purpose, text};

const NOTICE: Duration = Duration::days(30);
const LAST_DAYS: Duration = Duration::days(7);
const FEE_PLACES: u32 = 4;
const MAX_SIGNERS: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fee {
    Amount(i64),
    Percentage(Decimal),
}

impl Fee {
    pub fn percentage(value: &str) -> Result<Self, UseCaseError> {
        let refuse = |message| UseCaseError::validation("fee", message);
        let is_plain = value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
        let percentage = Decimal::from_str_exact(value)
            .ok()
            .filter(|percentage| is_plain && percentage.normalize().scale() <= FEE_PLACES)
            .ok_or_else(|| refuse("Use até 4 casas decimais, como 2,6."))?;
        if percentage > Decimal::ONE_HUNDRED {
            return Err(refuse("A porcentagem vai de 0 a 100."));
        }
        Ok(Self::Percentage(percentage.normalize()))
    }

    pub fn amount(cents: i64) -> Result<Self, UseCaseError> {
        match cents {
            0.. => Ok(Self::Amount(cents)),
            _ => Err(UseCaseError::validation("fee", "Informe um valor válido.")),
        }
    }
}

/// What the owner agreed to. `ends_on` is empty when it has no end.
#[derive(Clone, PartialEq, Eq)]
pub struct Terms {
    pub purpose: Purpose,
    pub given_to: String,
    pub is_exclusive: bool,
    pub exclusive_until: Option<Date>,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub fee: Option<Fee>,
}

impl Terms {
    pub fn checked(self) -> Result<Self, UseCaseError> {
        let given_to = text::required(
            "given_to",
            self.given_to,
            text::SHORT,
            "Informe a quem a autorização foi dada.",
        )?;
        let refuse = |field, message| Err(UseCaseError::validation(field, message));
        if self.ends_on.is_some_and(|end| end < self.starts_on) {
            return refuse("ends_on", "O fim não pode ser antes do início.");
        }
        if let Some(until) = self.exclusive_until {
            if !self.is_exclusive {
                return refuse(
                    "exclusive_until",
                    "Só uma autorização exclusiva tem fim da exclusividade.",
                );
            }
            if until < self.starts_on {
                return refuse(
                    "exclusive_until",
                    "O fim da exclusividade não pode ser antes do início.",
                );
            }
            if self.ends_on.is_some_and(|end| until > end) {
                return refuse(
                    "exclusive_until",
                    "O fim da exclusividade não pode ser depois do fim da autorização.",
                );
            }
        }
        Ok(Self { given_to, ..self })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SignedFile {
    pub file_name: String,
    pub storage_key: String,
    pub file_type: FileType,
    pub size_bytes: i64,
    pub sent_at: OffsetDateTime,
}

impl SignedFile {
    pub fn new(
        name: String,
        file_type: FileType,
        size_bytes: i64,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            file_name: file_name(name)?,
            storage_key: storage_key(Authorization::FOLDER, Uuid::now_v7(), file_type),
            file_type,
            size_bytes,
            sent_at: now,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizationRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub action_id: Uuid,
    pub terms: Terms,
    /// The owners who gave it and were not anonymized, also after they stop owning the property.
    pub signer_ids: Vec<Uuid>,
    pub anonymized_signers: i16,
    pub file: Option<SignedFile>,
    /// The last day, when it was ended by hand.
    pub ended_on: Option<Date>,
    pub registered_by_member_id: Uuid,
    pub version: i64,
    pub created_at: OffsetDateTime,
}

/// The written permission of the owners to offer the property.
#[derive(Clone, PartialEq, Eq)]
pub struct Authorization(AuthorizationRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It starts later.
    Scheduled,
    InForce,
    /// In force, and near its end.
    Expiring,
    Expired,
    /// Ended by hand.
    Ended,
    /// Another one took its place before its end.
    Replaced,
}

impl Authorization {
    pub const FOLDER: &str = "property-authorizations";

    pub fn new(record: AuthorizationRecord) -> Result<Self, UseCaseError> {
        check_signers(&record.signer_ids)?;
        Ok(Self(record))
    }

    pub fn restore(record: AuthorizationRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &AuthorizationRecord {
        &self.0
    }

    pub fn last_day(&self) -> Option<Date> {
        self.0.ended_on.or(self.0.terms.ends_on)
    }

    pub fn is_for(&self, kind: PriceKind) -> bool {
        self.0.terms.purpose.has(kind)
    }

    fn started(&self, today: Date) -> bool {
        self.0.terms.starts_on <= today
    }

    fn by_itself(&self, today: Date) -> Standing {
        let is_ended = self.0.ended_on.is_some();
        match self.last_day() {
            _ if !self.started(today) => Standing::Scheduled,
            Some(last) if last < today && is_ended => Standing::Ended,
            Some(last) if last < today => Standing::Expired,
            Some(last) if !is_ended && last <= noticed_until(today) => Standing::Expiring,
            _ => Standing::InForce,
        }
    }

    pub fn at_version(&self, version: i64) -> Result<AuthorizationRecord, UseCaseError> {
        if self.0.version != version {
            return Err(UseCaseError::Conflict("property authorization".into()));
        }
        Ok(AuthorizationRecord {
            version: version + 1,
            ..self.0.clone()
        })
    }

    pub fn corrected(
        &self,
        version: i64,
        terms: Terms,
        signer_ids: Vec<Uuid>,
    ) -> Result<Self, UseCaseError> {
        let record = self.at_version(version)?;
        check_signers(&signer_ids)?;
        let corrected = Self(AuthorizationRecord {
            terms,
            signer_ids,
            ..record
        });
        if let Some(last) = self.0.ended_on {
            corrected.check_last_day(last, "starts_on")?;
        }
        Ok(corrected)
    }

    pub fn ended(&self, version: i64, last_day: Date, today: Date) -> Result<Self, UseCaseError> {
        if !self.started(today) {
            return Err(UseCaseError::Refused(
                "Esta autorização ainda não começou. Corrija os dados em vez de encerrar.".into(),
            ));
        }
        self.check_last_day(last_day, "last_day")?;
        Ok(Self(AuthorizationRecord {
            ended_on: Some(last_day),
            ..self.at_version(version)?
        }))
    }

    fn check_last_day(&self, last_day: Date, field: &str) -> Result<(), UseCaseError> {
        let terms = &self.0.terms;
        if last_day < terms.starts_on || terms.ends_on.is_some_and(|end| last_day > end) {
            return Err(UseCaseError::validation(
                field,
                "O último dia fica entre o início e o fim da autorização.",
            ));
        }
        Ok(())
    }

    pub fn with_file(&self, version: i64, file: SignedFile) -> Result<Self, UseCaseError> {
        Ok(Self(AuthorizationRecord {
            file: Some(file),
            ..self.at_version(version)?
        }))
    }

    pub fn changed_fields(&self, after: &Self) -> Vec<AuthorizationField> {
        let (before, after) = (&self.0, &after.0);
        let (old, new) = (&before.terms, &after.terms);
        let sorted = |ids: &[Uuid]| {
            let mut ids = ids.to_vec();
            ids.sort_unstable();
            ids
        };
        [
            (
                AuthorizationField::Signers,
                sorted(&before.signer_ids) != sorted(&after.signer_ids),
            ),
            (AuthorizationField::GivenTo, old.given_to != new.given_to),
            (AuthorizationField::Purpose, old.purpose != new.purpose),
            (
                AuthorizationField::Exclusivity,
                (old.is_exclusive, old.exclusive_until) != (new.is_exclusive, new.exclusive_until),
            ),
            (AuthorizationField::Start, old.starts_on != new.starts_on),
            (AuthorizationField::End, old.ends_on != new.ends_on),
            (AuthorizationField::Fee, old.fee != new.fee),
        ]
        .into_iter()
        .filter_map(|(field, is_changed)| is_changed.then_some(field))
        .collect()
    }
}

fn check_signers(ids: &[Uuid]) -> Result<(), UseCaseError> {
    let refuse = |message| Err(UseCaseError::validation("signer_ids", message));
    let repeats = |(index, id): (usize, &Uuid)| ids[..index].contains(id);
    match ids.len() {
        0 => refuse("Escolha quem deu a autorização."),
        1..=MAX_SIGNERS if !ids.iter().enumerate().any(repeats) => Ok(()),
        _ => refuse("Escolha cada proprietário uma vez, no máximo 10."),
    }
}

impl fmt::Debug for Authorization {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Authorization({}, ..)", self.0.id)
    }
}

/// The one that counts for a purpose: of the ones that started, the last to start. It stays so
/// after its end, and the one before it never comes back.
fn current(all: &[Authorization], kind: PriceKind, today: Date) -> Option<&Authorization> {
    all.iter()
        .filter(|one| one.is_for(kind) && one.started(today))
        .max_by_key(|one| (one.0.terms.starts_on, one.0.created_at, one.0.id))
}

pub fn standing(all: &[Authorization], one: &Authorization, today: Date) -> Standing {
    let by_itself = one.by_itself(today);
    match by_itself {
        Standing::InForce | Standing::Expiring if is_replaced(all, one, today) => {
            Standing::Replaced
        }
        by_itself => by_itself,
    }
}

/// Whether other ones already took its place for everything it is for.
pub fn is_replaced(all: &[Authorization], one: &Authorization, today: Date) -> bool {
    let counts =
        |kind: &PriceKind| current(all, *kind, today).is_some_and(|other| other.0.id == one.0.id);
    one.started(today) && !PriceKind::ALL.iter().any(counts)
}

/// The notice is given of what ends until this day.
pub fn noticed_until(today: Date) -> Date {
    today + NOTICE
}

/// In the last 7 days and after the end.
pub fn is_urgent(ends_on: Date, today: Date) -> bool {
    ends_on - today <= LAST_DAYS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Situation {
    pub kind: PriceKind,
    /// None when there is no authorization for it.
    pub standing: Option<Standing>,
    pub starts_on: Option<Date>,
    pub last_day: Option<Date>,
}

/// One for each purpose of the property. Without one that started, the next to start.
pub fn situations(all: &[Authorization], purpose: Purpose, today: Date) -> Vec<Situation> {
    let kinds = PriceKind::ALL.iter().copied();
    let kinds = kinds.filter(|kind| purpose.has(*kind));
    let situation = |kind| {
        let next = || {
            all.iter()
                .filter(|one| one.is_for(kind))
                .min_by_key(|one| one.0.terms.starts_on)
        };
        let shown = current(all, kind, today).or_else(next);
        Situation {
            kind,
            standing: shown.map(|one| one.by_itself(today)),
            starts_on: shown.map(|one| one.0.terms.starts_on),
            last_day: shown.and_then(Authorization::last_day),
        }
    };
    kinds.map(situation).collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 12 - 24);

    fn terms(purpose: Purpose, starts_on: Date, ends_on: Option<Date>) -> Terms {
        Terms {
            purpose,
            given_to: "Imobiliária Inventada".into(),
            is_exclusive: false,
            exclusive_until: None,
            starts_on,
            ends_on,
            fee: None,
        }
    }

    fn given(purpose: Purpose, starts_on: Date, ends_on: Option<Date>) -> Authorization {
        Authorization(AuthorizationRecord {
            id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            property_id: Uuid::now_v7(),
            action_id: Uuid::now_v7(),
            terms: terms(purpose, starts_on, ends_on),
            signer_ids: vec![Uuid::now_v7()],
            anonymized_signers: 0,
            file: None,
            ended_on: None,
            registered_by_member_id: Uuid::now_v7(),
            version: 1,
            created_at: clock::now(),
        })
    }

    fn alone(one: &Authorization) -> Standing {
        standing(std::slice::from_ref(one), one, TODAY)
    }

    #[test]
    fn the_last_day_still_counts_and_the_notice_begins_30_days_before() {
        for (ends_on, expected) in [
            (date!(2026 - 12 - 23), Standing::Expired),
            (TODAY, Standing::Expiring),
            (date!(2026 - 12 - 31), Standing::Expiring),
            (date!(2027 - 01 - 01), Standing::Expiring),
            (date!(2027 - 01 - 23), Standing::Expiring),
            (date!(2027 - 01 - 24), Standing::InForce),
        ] {
            let one = given(Purpose::Sale, date!(2026 - 01 - 01), Some(ends_on));
            assert_eq!(alone(&one), expected, "{ends_on}");
        }
        let urgent = |ends_on| is_urgent(ends_on, TODAY);
        assert!(urgent(date!(2026 - 12 - 23)) && urgent(TODAY) && urgent(date!(2026 - 12 - 31)));
        assert!(!urgent(date!(2027 - 01 - 01)));
        let endless = given(Purpose::Sale, date!(2016 - 01 - 01), None);
        assert_eq!(alone(&endless), Standing::InForce);
        let today = given(Purpose::Sale, TODAY, None);
        assert_eq!(alone(&today), Standing::InForce);
        let later = given(Purpose::Sale, date!(2026 - 12 - 25), None);
        assert_eq!(alone(&later), Standing::Scheduled);
    }

    #[test]
    fn one_ended_by_hand_is_in_force_until_its_last_day_and_gives_no_notice() {
        let endless = given(Purpose::Sale, date!(2026 - 01 - 01), None);
        let ended = endless.ended(1, TODAY, TODAY).unwrap();
        assert_eq!(
            (alone(&ended), ended.record().version),
            (Standing::InForce, 2)
        );
        let ended = endless.ended(1, date!(2026 - 12 - 23), TODAY).unwrap();
        assert_eq!(alone(&ended), Standing::Ended);
        assert!(matches!(
            endless.ended(2, TODAY, TODAY),
            Err(UseCaseError::Conflict(_))
        ));
        assert!(endless.ended(1, date!(2025 - 12 - 31), TODAY).is_err());
        let term = given(Purpose::Sale, date!(2026 - 01 - 01), Some(TODAY));
        assert!(term.ended(1, date!(2026 - 12 - 25), TODAY).is_err());
        let later = given(Purpose::Sale, date!(2026 - 12 - 29), None);
        assert!(matches!(
            later.ended(1, date!(2026 - 12 - 30), TODAY),
            Err(UseCaseError::Refused(_))
        ));
        let moved = terms(Purpose::Sale, date!(2026 - 12 - 24), None);
        assert!(ended.corrected(2, moved, vec![Uuid::now_v7()]).is_err());
    }

    #[test]
    fn a_new_one_takes_the_place_from_its_start_and_only_for_its_purpose() {
        let both = given(Purpose::SaleAndRent, date!(2026 - 01 - 01), None);
        let sale = given(
            Purpose::Sale,
            date!(2026 - 12 - 01),
            Some(date!(2026 - 12 - 10)),
        );
        let rent = given(Purpose::Rent, date!(2026 - 12 - 25), None);
        let all = [both.clone(), sale.clone(), rent.clone()];
        let shown = |today| {
            situations(&all, Purpose::SaleAndRent, today)
                .into_iter()
                .map(|one| (one.standing.unwrap(), one.starts_on.unwrap()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown(TODAY),
            [
                (Standing::Expired, date!(2026 - 12 - 01)),
                (Standing::InForce, date!(2026 - 01 - 01))
            ]
        );
        assert_eq!(standing(&all, &both, TODAY), Standing::InForce);
        assert_eq!(standing(&all, &rent, TODAY), Standing::Scheduled);
        let tomorrow = date!(2026 - 12 - 25);
        assert_eq!(standing(&all, &both, tomorrow), Standing::Replaced);
        assert!(is_replaced(&all, &both, tomorrow) && !is_replaced(&all, &both, TODAY));
        assert!(!is_replaced(&all, &sale, tomorrow) && !is_replaced(&all, &rent, TODAY));
        assert_eq!(shown(tomorrow)[1], (Standing::InForce, tomorrow));
    }

    #[test]
    fn each_purpose_of_the_property_has_its_situation() {
        let sale = given(Purpose::Sale, date!(2027 - 02 - 01), None);
        let shown = situations(std::slice::from_ref(&sale), Purpose::SaleAndRent, TODAY);
        assert_eq!(shown[0].standing, Some(Standing::Scheduled));
        assert_eq!((shown[1].kind, shown[1].standing), (PriceKind::Rent, None));
        assert_eq!(situations(&[sale], Purpose::Rent, TODAY), shown[1..]);
    }

    #[test]
    fn the_dates_and_the_exclusivity_agree() {
        let whole = Terms {
            is_exclusive: true,
            exclusive_until: Some(TODAY),
            ..terms(
                Purpose::Sale,
                date!(2026 - 12 - 01),
                Some(date!(2027 - 06 - 01)),
            )
        };
        assert!(whole.clone().checked().is_ok());
        let field = |terms: Terms| {
            let error = terms.checked().err().unwrap();
            error.body().error.field.unwrap()
        };
        let not_exclusive = Terms {
            is_exclusive: false,
            ..whole.clone()
        };
        assert_eq!(field(not_exclusive), "exclusive_until");
        for until in [date!(2026 - 11 - 30), date!(2027 - 06 - 02)] {
            let outside = Terms {
                exclusive_until: Some(until),
                ..whole.clone()
            };
            assert_eq!(field(outside), "exclusive_until");
        }
        let ends_on = Some(date!(2026 - 11 - 30));
        assert_eq!(
            field(terms(Purpose::Sale, date!(2026 - 12 - 01), ends_on)),
            "ends_on"
        );
        for given_to in [String::from(" "), "a".repeat(121)] {
            let refused = Terms {
                given_to,
                ..whole.clone()
            };
            assert_eq!(field(refused), "given_to");
        }
    }

    #[test]
    fn the_fee_is_an_amount_or_up_to_100_percent() {
        assert!(Fee::amount(0).is_ok() && Fee::amount(-1).is_err());
        let fee = |value| Fee::percentage(value).unwrap();
        assert!(fee("5.5000") == fee("5.5"));
        for refused in ["", "-1", "5,5", "1e1", "5.55555", "100.1"] {
            assert!(Fee::percentage(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn who_gave_it_is_from_one_to_ten_different_people() {
        let one = given(Purpose::Sale, TODAY, None);
        let ids: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();
        let correct = |ids: &[Uuid]| one.corrected(1, one.record().terms.clone(), ids.to_vec());
        assert!(correct(&ids[..10]).is_ok());
        for refused in [&[][..], &[ids[0], ids[0]], &ids] {
            assert!(correct(refused).is_err());
        }
    }
}
