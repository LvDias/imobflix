use std::collections::HashSet;

use shared_kernel::UseCaseError;
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::floor_plan::MAX_FLOOR_PLANS;
use super::property::MAX_CENTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceListState {
    Waiting,
    InForce,
    Expired,
    Earlier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanPrice {
    pub price_cents: i64,
    pub down_payment_cents: Option<i64>,
    pub installment_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceList {
    pub id: Uuid,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub saved_by_member_id: Uuid,
    pub saved_at: OffsetDateTime,
    /// It had started when a correction moved its first day.
    pub started_before_a_correction: bool,
}

impl PriceList {
    pub fn days(&self) -> PriceListDays {
        PriceListDays {
            starts_on: self.starts_on,
            ends_on: self.ends_on,
        }
    }

    /// `current_id` is the last one that started. The last day still counts.
    pub fn state(&self, current_id: Option<Uuid>, today: Date) -> PriceListState {
        if self.starts_on > today {
            PriceListState::Waiting
        } else if current_id != Some(self.id) {
            PriceListState::Earlier
        } else if self.ends_on.is_some_and(|ends_on| ends_on < today) {
            PriceListState::Expired
        } else {
            PriceListState::InForce
        }
    }
}

/// As it was typed, one for each floor plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedPrice {
    pub floor_plan_id: Uuid,
    pub price_cents: Option<i64>,
    pub down_payment_cents: Option<i64>,
    pub installment_cents: Option<i64>,
}

impl TypedPrice {
    /// None: this floor plan has no price in the list.
    fn checked(self, place: usize) -> Result<Option<(Uuid, PlanPrice)>, UseCaseError> {
        let refuse = |field: &str, message: &str| {
            let field = format!("prices[{place}].{field}");
            Err(UseCaseError::validation(&field, message))
        };
        let Some(price_cents) = self.price_cents else {
            if self.down_payment_cents.is_some() || self.installment_cents.is_some() {
                return refuse("price_cents", "Informe também o preço.");
            }
            return Ok(None);
        };
        if !(1..=MAX_CENTS).contains(&price_cents) {
            let message = "Informe um valor maior que zero, até R$ 999.999.999,99.";
            return refuse("price_cents", message);
        }
        for (field, cents) in [
            ("down_payment_cents", self.down_payment_cents),
            ("installment_cents", self.installment_cents),
        ] {
            if cents.is_some_and(|cents| !(0..=MAX_CENTS).contains(&cents)) {
                return refuse(field, "Informe um valor de zero até R$ 999.999.999,99.");
            }
        }
        if self
            .down_payment_cents
            .is_some_and(|cents| cents > price_cents)
        {
            return refuse("down_payment_cents", "A entrada não pode passar do preço.");
        }
        let price = PlanPrice {
            price_cents,
            down_payment_cents: self.down_payment_cents,
            installment_cents: self.installment_cents,
        };
        Ok(Some((self.floor_plan_id, price)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceListDays {
    pub starts_on: Date,
    pub ends_on: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceListContent {
    pub days: PriceListDays,
    pub prices: Vec<(Uuid, PlanPrice)>,
}

impl PriceListContent {
    pub fn new(days: PriceListDays, typed: Vec<TypedPrice>) -> Result<Self, UseCaseError> {
        if days.ends_on.is_some_and(|ends_on| ends_on < days.starts_on) {
            let message = "O último dia não pode ser antes do primeiro.";
            return Err(UseCaseError::validation("ends_on", message));
        }
        let ids: HashSet<Uuid> = typed.iter().map(|price| price.floor_plan_id).collect();
        if ids.len() != typed.len() || typed.len() as i64 > MAX_FLOOR_PLANS {
            let message = "Informe cada planta uma vez, até 100 plantas.";
            return Err(UseCaseError::validation("prices", message));
        }
        let mut prices = Vec::new();
        for (place, price) in typed.into_iter().enumerate() {
            prices.extend(price.checked(place)?);
        }
        Ok(Self { days, prices })
    }

    /// A new list has one of its own. A correction may have none, when prices of removed floor
    /// plans stay.
    pub fn with_a_price(self) -> Result<Self, UseCaseError> {
        match self.prices.is_empty() {
            true => Err(without_price()),
            false => Ok(self),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCorrection {
    pub floor_plan_id: Uuid,
    pub from: Option<PlanPrice>,
    pub to: Option<PlanPrice>,
}

/// What a correction changes in a saved list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Corrections {
    /// From and to.
    pub days: Option<(PriceListDays, PriceListDays)>,
    pub prices: Vec<PriceCorrection>,
}

impl Corrections {
    pub fn between(before: &PriceListContent, after: &PriceListContent) -> Self {
        let of = |prices: &[(Uuid, PlanPrice)], id: Uuid| {
            let found = prices.iter().find(|(other, _)| *other == id);
            found.map(|(_, price)| *price)
        };
        let taken_out = before
            .prices
            .iter()
            .filter(|(id, _)| of(&after.prices, *id).is_none());
        let prices = after
            .prices
            .iter()
            .chain(taken_out)
            .map(|(id, _)| PriceCorrection {
                floor_plan_id: *id,
                from: of(&before.prices, *id),
                to: of(&after.prices, *id),
            });
        Self {
            days: (before.days != after.days).then_some((before.days, after.days)),
            prices: prices.filter(|price| price.from != price.to).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.days.is_none() && self.prices.is_empty()
    }
}

pub fn without_price() -> UseCaseError {
    UseCaseError::validation("prices", "Informe o preço de pelo menos uma planta.")
}

pub fn first_day_taken(starts_on: Date) -> UseCaseError {
    let day = starts_on.format(format_description!("[day]/[month]/[year]"));
    let day = day.unwrap_or_else(|_| starts_on.to_string());
    let message = format!("Já existe uma tabela que começa em {day}. Corrija aquela.");
    UseCaseError::validation("starts_on", &message)
}

/// The last one that started, in force or expired, and the next to start. The ones before the
/// first never come back.
pub fn current_and_next(
    lists: impl IntoIterator<Item = PriceList>,
    today: Date,
) -> (Option<PriceList>, Option<PriceList>) {
    let (started, waiting): (Vec<_>, Vec<_>) =
        lists.into_iter().partition(|list| list.starts_on <= today);
    (
        started.into_iter().max_by_key(|list| list.starts_on),
        waiting.into_iter().min_by_key(|list| list.starts_on),
    )
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn list(starts_on: Date, ends_on: Option<Date>) -> PriceList {
        PriceList {
            id: Uuid::now_v7(),
            starts_on,
            ends_on,
            saved_by_member_id: Uuid::now_v7(),
            saved_at: datetime!(2026-12-25 12:00 UTC),
            started_before_a_correction: false,
        }
    }

    #[test]
    fn there_is_never_a_day_with_two_lists_and_an_expired_one_stays_until_the_next() {
        let january = list(date!(2027 - 01 - 01), Some(date!(2027 - 01 - 31)));
        let march = list(date!(2027 - 03 - 01), None);
        for (today, state, current, next) in [
            (date!(2026 - 12 - 31), None, None, Some(&january)),
            (
                date!(2027 - 01 - 31),
                Some(PriceListState::InForce),
                Some(&january),
                Some(&march),
            ),
            (
                date!(2027 - 02 - 01),
                Some(PriceListState::Expired),
                Some(&january),
                Some(&march),
            ),
            (
                date!(2027 - 03 - 01),
                Some(PriceListState::InForce),
                Some(&march),
                None,
            ),
        ] {
            let found = current_and_next([march.clone(), january.clone()], today);
            assert_eq!((found.0.as_ref(), found.1.as_ref()), (current, next));
            let id = found.0.as_ref().map(|list| list.id);
            assert_eq!(found.0.map(|list| list.state(id, today)), state, "{today}");
        }
        let earlier = january.state(Some(march.id), date!(2027 - 03 - 01));
        assert_eq!(earlier, PriceListState::Earlier);
        let waiting = march.state(Some(january.id), date!(2027 - 02 - 28));
        assert_eq!(waiting, PriceListState::Waiting);
    }

    const DAYS: PriceListDays = PriceListDays {
        starts_on: date!(2027 - 01 - 01),
        ends_on: Some(date!(2027 - 01 - 01)),
    };

    fn typed(price: Option<i64>, down: Option<i64>, installment: Option<i64>) -> TypedPrice {
        TypedPrice {
            floor_plan_id: Uuid::now_v7(),
            price_cents: price,
            down_payment_cents: down,
            installment_cents: installment,
        }
    }

    #[test]
    fn each_wrong_field_is_refused_by_its_name_and_its_place() {
        let good = || typed(Some(100), Some(100), Some(0));
        let twice = good();
        for (typed, field) in [
            (vec![], "prices"),
            (vec![typed(None, None, None)], "prices"),
            (vec![twice.clone(), twice], "prices"),
            ((0..101).map(|_| good()).collect(), "prices"),
            (
                vec![good(), typed(Some(0), None, None)],
                "prices[1].price_cents",
            ),
            (
                vec![typed(Some(MAX_CENTS + 1), None, None)],
                "prices[0].price_cents",
            ),
            (vec![typed(None, Some(1), None)], "prices[0].price_cents"),
            (vec![typed(None, None, Some(1))], "prices[0].price_cents"),
            (
                vec![good(), typed(Some(100), Some(101), None)],
                "prices[1].down_payment_cents",
            ),
            (
                vec![typed(Some(100), Some(-1), None)],
                "prices[0].down_payment_cents",
            ),
            (
                vec![typed(Some(100), None, Some(-1))],
                "prices[0].installment_cents",
            ),
        ] {
            let error = PriceListContent::new(DAYS, typed).and_then(PriceListContent::with_a_price);
            let error = error.unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        let backwards = PriceListDays {
            ends_on: Some(date!(2026 - 12 - 31)),
            ..DAYS
        };
        let error = PriceListContent::new(backwards, vec![good()]).unwrap_err();
        assert_eq!(error.body().error.field.as_deref(), Some("ends_on"));
        let content = PriceListContent::new(DAYS, vec![typed(None, None, None), good()]);
        assert_eq!(content.unwrap().prices.len(), 1);
    }

    #[test]
    fn a_correction_tells_only_what_changed() {
        let price = |price_cents| PlanPrice {
            price_cents,
            down_payment_cents: None,
            installment_cents: None,
        };
        let [same, changed, out, new] = std::array::from_fn(|_| Uuid::now_v7());
        let before = PriceListContent {
            days: DAYS,
            prices: vec![(same, price(1)), (changed, price(2)), (out, price(3))],
        };
        assert!(Corrections::between(&before, &before).is_empty());
        let after = PriceListContent {
            days: PriceListDays {
                ends_on: None,
                ..DAYS
            },
            prices: vec![(new, price(5)), (changed, price(4)), (same, price(1))],
        };
        let found = Corrections::between(&before, &after);
        assert_eq!(found.days, Some((DAYS, after.days)));
        let prices = found.prices.iter();
        let prices: Vec<_> = prices
            .map(|one| (one.floor_plan_id, one.from, one.to))
            .collect();
        assert_eq!(
            prices,
            [
                (new, None, Some(price(5))),
                (changed, Some(price(2)), Some(price(4))),
                (out, Some(price(3)), None),
            ]
        );
    }
}
