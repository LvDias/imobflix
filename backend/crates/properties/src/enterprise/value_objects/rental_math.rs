//! The dates and the amounts of a rental. Nothing here moves money.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::UseCaseError;
use time::{Date, Duration, Month};

const VACATION_DAYS: i64 = 90;
const FEE_PLACES: u32 = 2;
const ADJUSTMENT_PLACES: u32 = 4;
const SHARE_PLACES: u32 = 4;
const DAYS_OF_A_MONTH: i64 = 30;

/// The same day of another month, or its last one when it is shorter.
pub fn plus_months(date: Date, months: i32) -> Date {
    let index = date.year() * 12 + i32::from(u8::from(date.month())) - 1 + months;
    let year = index.div_euclid(12);
    let month = Month::January.nth_next(u8::try_from(index.rem_euclid(12)).unwrap_or_default());
    let day = date.day().min(month.length(year));
    let limit = if months < 0 { Date::MIN } else { Date::MAX };
    Date::from_calendar_date(year, month, day).unwrap_or(limit)
}

/// The first day counts.
pub fn fits_a_vacation(starts_on: Date, ends_on: Date) -> bool {
    (ends_on - starts_on).whole_days() < VACATION_DAYS
}

/// When the tenant of a commercial rental may ask for the renewal in court (Law 8.245/1991, art. 51, § 5).
pub fn renewal_window(ends_on: Date) -> [Date; 2] {
    [plus_months(ends_on, -12), plus_months(ends_on, -6)]
}

pub fn is_early_adjustment(counted_from: Date, starts_on: Date) -> bool {
    starts_on < plus_months(counted_from, 12)
}

fn percentage(field: &str, value: &str, places: u32) -> Result<Decimal, UseCaseError> {
    let digits = value.strip_prefix('-').unwrap_or(value);
    let is_plain = digits
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    Decimal::from_str_exact(value)
        .ok()
        .map(|percentage| percentage.normalize())
        .filter(|percentage| is_plain && percentage.scale() <= places)
        .ok_or_else(|| {
            let message = format!("Use até {places} casas decimais, como 4,82.");
            UseCaseError::validation(field, &message)
        })
}

pub fn fee_percentage(value: &str) -> Result<Decimal, UseCaseError> {
    let percentage = percentage("fee", value, FEE_PLACES)?;
    if percentage.is_sign_negative() || percentage > Decimal::ONE_HUNDRED {
        return Err(UseCaseError::validation(
            "fee",
            "A porcentagem vai de 0 a 100.",
        ));
    }
    Ok(percentage)
}

/// The part of a landlord in the transfers.
pub fn share_percentage(value: &str) -> Result<Decimal, UseCaseError> {
    let percentage = percentage("landlord_shares", value, SHARE_PLACES)?;
    if percentage.is_sign_negative() || percentage > Decimal::ONE_HUNDRED {
        return Err(UseCaseError::validation(
            "landlord_shares",
            "A porcentagem vai de 0 a 100.",
        ));
    }
    Ok(percentage)
}

pub fn adjustment_percentage(value: &str) -> Result<Decimal, UseCaseError> {
    let percentage = percentage("percentage", value, ADJUSTMENT_PLACES)?;
    let message = match percentage {
        zero if zero.is_zero() => "Com 0%, o aluguel não muda.",
        value if value <= -Decimal::ONE_HUNDRED => "A redução precisa ser menor que 100%.",
        value if value > Decimal::ONE_HUNDRED => "O reajuste vai até 100%.",
        _ => return Ok(percentage),
    };
    Err(UseCaseError::validation("percentage", message))
}

/// Of an amount in cents, rounded to the cent, half up.
fn percent_of(cents: i64, percentage: Decimal) -> Option<i64> {
    (Decimal::from(cents) * percentage / Decimal::ONE_HUNDRED)
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
}

/// Empty when the result is not an amount.
pub fn adjusted_rent(rent_cents: i64, percentage: Decimal) -> Option<i64> {
    percent_of(rent_cents, Decimal::ONE_HUNDRED + percentage).filter(|cents| *cents > 0)
}

/// `base_cents` is the rent, alone or with the condominium fee and the property tax.
pub fn monthly_fee(base_cents: i64, percentage: Decimal) -> Option<i64> {
    percent_of(base_cents, percentage)
}

/// `cents` × `part` ÷ `whole`, rounded once to the cent, half up. Zero of nothing.
pub fn proportion(cents: i64, part: i64, whole: i64) -> i64 {
    if whole == 0 {
        return 0;
    }
    (Decimal::from(cents) * Decimal::from(part) / Decimal::from(whole))
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap_or_default()
}

/// In proportion to the weights, always adding up to `cents`: the ones that are left go one by one to the first
/// weights that are not zero. Nothing without any weight.
pub fn split(cents: i64, weights: &[Decimal]) -> Vec<i64> {
    let whole: Decimal = weights.iter().sum();
    if whole.is_zero() {
        return vec![0; weights.len()];
    }
    let part = |weight: &Decimal| {
        let part = Decimal::from(cents) * weight / whole;
        part.floor().to_i64().unwrap_or_default()
    };
    let mut parts: Vec<i64> = weights.iter().map(part).collect();
    let mut left = cents - parts.iter().sum::<i64>();
    for (part, weight) in parts.iter_mut().zip(weights) {
        if left > 0 && !weight.is_zero() {
            *part += 1;
            left -= 1;
        }
    }
    parts
}

fn whole_months(from: Date, to: Date) -> i32 {
    let index = |date: Date| date.year() * 12 + i32::from(u8::from(date.month()));
    let months = index(to) - index(from);
    match plus_months(from, months) > to {
        true => months - 1,
        false => months,
    }
}

/// Thirtieths of a month: whole months, and the days of a part of one over 30.
fn thirtieths(from: Date, to: Date) -> i64 {
    let whole = whole_months(from, to);
    let days = (to - plus_months(from, whole)).whole_days();
    i64::from(whole) * DAYS_OF_A_MONTH + days
}

fn months(thirtieths: i64) -> String {
    (Decimal::from(thirtieths) / Decimal::from(DAYS_OF_A_MONTH))
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
        .normalize()
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Penalty {
    pub cents: i64,
    left: i64,
    total: i64,
}

impl Penalty {
    /// The agreed penalty in proportion to the time left (art. 4). None from the end on.
    ///
    /// The end is the last day in force, except when it is the same day of the month as the start, which
    /// is how a term in months is counted by law: 30 months may end on 30/06 or on 01/07.
    pub fn of(agreed_cents: i64, [starts_on, ends_on]: [Date; 2], ended_on: Date) -> Option<Self> {
        if ended_on >= ends_on {
            return None;
        }
        let whole = whole_months(starts_on, ends_on);
        let is_the_same_day = whole > 0 && plus_months(starts_on, whole) == ends_on;
        let after_the_last_day = Duration::days(i64::from(!is_the_same_day));
        let term_end = ends_on.saturating_add(after_the_last_day);
        // A renewed term may only start later.
        let left_from = ended_on.saturating_add(after_the_last_day).max(starts_on);
        let total = thirtieths(starts_on, term_end);
        let left = thirtieths(left_from, term_end).min(total);
        let cents = (Decimal::from(agreed_cents) * Decimal::from(left) / Decimal::from(total))
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()?;
        Some(Self { cents, left, total })
    }

    pub fn months_left(self) -> String {
        months(self.left)
    }

    pub fn total_months(self) -> String {
        months(self.total)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const RENT: i64 = 250_000;

    fn field(result: Result<Decimal, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Validation { field, .. }) => field.unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn adjusted(rent_cents: i64, percentage: &str) -> Option<i64> {
        adjusted_rent(rent_cents, adjustment_percentage(percentage).unwrap())
    }

    fn shares(values: &[&str]) -> Vec<Decimal> {
        let shares = values.iter().map(|value| share_percentage(value));
        shares.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn a_split_always_adds_up_and_the_cents_left_go_to_the_first_ones() {
        for (cents, weights, expected) in [
            (
                116_129,
                shares(&["33.3334", "33.3333", "33.3333"]),
                vec![38_710, 38_710, 38_709],
            ),
            (100, shares(&["0", "50", "50"]), vec![0, 50, 50]),
            (101, shares(&["0", "50", "50"]), vec![0, 51, 50]),
            (1, shares(&["99.9999", "0.0001"]), vec![1, 0]),
            (225_000, shares(&["100"]), vec![225_000]),
            (0, shares(&["60", "40"]), vec![0, 0]),
            (100, shares(&["0", "0"]), vec![0, 0]),
            (100, vec![], vec![]),
        ] {
            assert_eq!(split(cents, &weights), expected, "{cents} {weights:?}");
        }
    }

    #[test]
    fn a_share_goes_from_0_to_100_with_up_to_4_decimals() {
        for value in ["0", "100", "33.3334", "12.50"] {
            assert!(share_percentage(value).is_ok(), "{value}");
        }
        for value in ["", "-1", "100.0001", "33.33334", "1e1", "33,3334"] {
            assert_eq!(field(share_percentage(value)), "landlord_shares", "{value}");
        }
    }

    #[test]
    fn a_shorter_month_uses_its_last_day() {
        for (from, months, expected) in [
            (date!(2027 - 01 - 31), 1, date!(2027 - 02 - 28)),
            (date!(2028 - 01 - 31), 1, date!(2028 - 02 - 29)),
            (date!(2027 - 01 - 31), 3, date!(2027 - 04 - 30)),
            (date!(2027 - 01 - 31), 12, date!(2028 - 01 - 31)),
            (date!(2028 - 02 - 29), 12, date!(2029 - 02 - 28)),
            (date!(2028 - 02 - 29), 48, date!(2032 - 02 - 29)),
            (date!(2027 - 12 - 15), 1, date!(2028 - 01 - 15)),
            (date!(2028 - 08 - 31), -6, date!(2028 - 02 - 29)),
            (date!(2027 - 01 - 15), -12, date!(2026 - 01 - 15)),
        ] {
            assert_eq!(plus_months(from, months), expected, "{from} {months}");
        }
        assert_eq!(plus_months(date!(9999 - 12 - 31), 12), Date::MAX);
    }

    #[test]
    fn a_vacation_has_at_most_90_days_with_the_first_one() {
        let starts_on = date!(2027 - 01 - 01);
        assert!(fits_a_vacation(starts_on, starts_on));
        assert!(fits_a_vacation(starts_on, date!(2027 - 03 - 31)));
        assert!(!fits_a_vacation(starts_on, date!(2027 - 04 - 01)));
    }

    #[test]
    fn the_renewal_is_asked_for_from_a_year_to_6_months_before_the_end() {
        let window = [date!(2027 - 08 - 31), date!(2028 - 02 - 29)];
        assert_eq!(renewal_window(date!(2028 - 08 - 31)), window);
    }

    #[test]
    fn an_adjustment_is_early_until_the_day_that_makes_a_year() {
        for (from, day_before, day) in [
            (
                date!(2027 - 01 - 31),
                date!(2028 - 01 - 30),
                date!(2028 - 01 - 31),
            ),
            (
                date!(2028 - 02 - 29),
                date!(2029 - 02 - 27),
                date!(2029 - 02 - 28),
            ),
        ] {
            assert!(is_early_adjustment(from, day_before));
            assert!(!is_early_adjustment(from, day));
        }
    }

    #[test]
    fn an_adjustment_is_rounded_to_the_cent_half_up() {
        assert_eq!(adjusted(RENT, "4.82"), Some(262_050));
        assert_eq!(adjusted(RENT, "-1"), Some(247_500));
        // 100.50 and 100.4999
        assert_eq!(adjusted(100, "0.5"), Some(101));
        assert_eq!(adjusted(100, "0.4999"), Some(100));
        assert_eq!(adjusted(1, "-99"), None);
    }

    #[test]
    fn the_percentage_of_an_adjustment_has_limits() {
        for valid in ["4.8213", "-4.8213", "100", "-99.9999", "4.82000"] {
            assert!(adjustment_percentage(valid).is_ok(), "{valid}");
        }
        for refused in [
            "", "-", "--1", "+1", "4,82", "1e1", "4.82131", "0", "-0", "-100", "100.0001",
        ] {
            let refused_in = field(adjustment_percentage(refused));
            assert_eq!(refused_in, "percentage", "{refused}");
        }
    }

    #[test]
    fn the_fee_is_of_the_rent_alone_or_with_the_charges() {
        let ten = fee_percentage("10").unwrap();
        assert_eq!(monthly_fee(RENT, ten), Some(25_000));
        assert_eq!(monthly_fee(RENT + 48_000, ten), Some(29_800));
        assert_eq!(monthly_fee(50, fee_percentage("1").unwrap()), Some(1));
        for valid in ["0", "100", "8.25"] {
            assert!(fee_percentage(valid).is_ok(), "{valid}");
        }
        for refused in ["8.255", "-1", "100.01", "dez"] {
            assert_eq!(field(fee_percentage(refused)), "fee", "{refused}");
        }
    }

    #[test]
    fn the_penalty_is_in_proportion_to_the_time_left() {
        // The last day in force, and the same day of the month as the start: both are 30 months.
        for (term, ended_on) in [
            (
                [date!(2026 - 01 - 01), date!(2028 - 06 - 30)],
                date!(2026 - 12 - 31),
            ),
            (
                [date!(2026 - 01 - 01), date!(2028 - 07 - 01)],
                date!(2027 - 01 - 01),
            ),
        ] {
            let penalty = Penalty::of(750_000, term, ended_on).unwrap();
            assert_eq!(penalty.cents, 450_000);
            assert_eq!(
                (penalty.months_left(), penalty.total_months()),
                ("18".into(), "30".into())
            );
        }
    }

    #[test]
    fn a_part_of_a_month_counts_in_days_over_30() {
        let term = [date!(2027 - 01 - 01), date!(2027 - 12 - 31)];
        let penalty = Penalty::of(120_000, term, date!(2027 - 06 - 15)).unwrap();
        // From 16/06 to 01/01 there are 6 months and 16 days.
        assert_eq!(penalty.cents, 65_333);
        assert_eq!(penalty.months_left(), "6.53");
        assert_eq!(penalty.total_months(), "12");
    }

    #[test]
    fn the_penalty_of_a_start_at_the_end_of_a_month() {
        for (term, ended_on, months) in [
            (
                [date!(2028 - 02 - 29), date!(2029 - 02 - 28)],
                date!(2028 - 08 - 29),
                ["6", "12"],
            ),
            (
                [date!(2027 - 01 - 31), date!(2027 - 07 - 31)],
                date!(2027 - 04 - 30),
                ["3.03", "6"],
            ),
        ] {
            let penalty = Penalty::of(100_000, term, ended_on).unwrap();
            assert_eq!([penalty.months_left(), penalty.total_months()], months);
        }
    }

    #[test]
    fn there_is_no_penalty_from_the_end_on_and_never_more_than_the_agreed_one() {
        let term = [date!(2027 - 01 - 01), date!(2027 - 12 - 31)];
        assert_eq!(Penalty::of(1, term, date!(2027 - 12 - 31)), None);
        assert_eq!(Penalty::of(1, term, date!(2028 - 01 - 10)), None);
        let before_the_renewed_term = Penalty::of(500, term, date!(2026 - 12 - 01)).unwrap();
        assert_eq!(before_the_renewed_term.cents, 500);
        let one_day = [date!(2027 - 01 - 01), date!(2027 - 01 - 02)];
        let shortest = Penalty::of(500, one_day, date!(2027 - 01 - 01)).unwrap();
        assert_eq!(shortest.cents, 250);
        let renewed_for_a_day = [date!(2027 - 01 - 02); 2];
        let penalty = Penalty::of(500, renewed_for_a_day, date!(2027 - 01 - 01)).unwrap();
        assert_eq!(penalty.cents, 500);
    }
}
