use std::fmt;

use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::UseCaseError;
use time::Date;

use crate::enterprise::value_objects::{Amount, text};

const NAME_MAX: usize = 120;
const CRECI_MAX: usize = 20;
const PERCENTAGE_PLACES: u32 = 4;
const STATES: [&str; 27] = [
    "AC", "AL", "AM", "AP", "BA", "CE", "DF", "ES", "GO", "MA", "MG", "MS", "MT", "PA", "PB", "PE",
    "PI", "PR", "RJ", "RN", "RO", "RR", "RS", "SC", "SE", "SP", "TO",
];

#[derive(Clone)]
pub enum ShareInput {
    Amount(i64),
    Percentage(String),
}

#[derive(Clone)]
pub struct PartnerData {
    pub name: String,
    pub creci: String,
    pub creci_state: String,
    pub share: ShareInput,
}

/// The other broker of the sale, and how much of the commission is theirs.
#[derive(Clone, PartialEq, Eq)]
pub struct Partner {
    pub name: String,
    pub creci: String,
    pub creci_state: String,
    /// None when the share was typed as an amount.
    pub percentage: Option<Decimal>,
    pub share: Amount,
    /// The day it was planned for, only while it is passed on: the entry then has the real day.
    pub planned_on: Option<Date>,
}

impl Partner {
    pub fn new(data: PartnerData, commission: Amount) -> Result<Self, UseCaseError> {
        let (percentage, share) = match data.share {
            ShareInput::Amount(cents) => (None, Amount::new("amount", cents)?),
            ShareInput::Percentage(text) => {
                let percentage = percentage(&text)?;
                (Some(percentage), share_of(commission, percentage)?)
            }
        };
        if share > commission {
            return Err(UseCaseError::validation(
                "amount",
                "A parte do parceiro não pode passar do valor da comissão.",
            ));
        }
        if !STATES.contains(&data.creci_state.as_str()) {
            return Err(UseCaseError::validation(
                "creci_state",
                "Escolha o estado do CRECI.",
            ));
        }
        Ok(Self {
            name: text::required("name", &data.name, NAME_MAX)?,
            creci: creci(&data.creci)?,
            creci_state: data.creci_state,
            percentage,
            share,
            planned_on: None,
        })
    }
}

impl fmt::Debug for Partner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Partner(..)")
    }
}

fn creci(value: &str) -> Result<String, UseCaseError> {
    let creci = text::required("creci", value, CRECI_MAX)?.to_uppercase();
    let is_known = |c: char| c.is_ascii_alphanumeric() || " -./".contains(c);
    if !creci.chars().any(|c| c.is_ascii_digit()) || !creci.chars().all(is_known) {
        return Err(UseCaseError::validation(
            "creci",
            "Número do CRECI inválido. Digite como está na carteira do parceiro.",
        ));
    }
    Ok(creci)
}

fn percentage(value: &str) -> Result<Decimal, UseCaseError> {
    let refused = |message| UseCaseError::validation("percentage", message);
    let is_plain = value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    let percentage = Decimal::from_str_exact(value)
        .ok()
        .filter(|found| is_plain && found.normalize().scale() <= PERCENTAGE_PLACES)
        .ok_or_else(|| refused("Use até 4 casas decimais, como 33,3333."))?;
    if percentage <= Decimal::ZERO || percentage > Decimal::ONE_HUNDRED {
        return Err(refused("Informe uma porcentagem acima de 0 e até 100."));
    }
    Ok(percentage)
}

fn share_of(commission: Amount, percentage: Decimal) -> Result<Amount, UseCaseError> {
    let cents = Decimal::from(commission.cents())
        .checked_mul(percentage)
        .and_then(|cents| cents.checked_div(Decimal::ONE_HUNDRED))
        .map(|cents| cents.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
        .and_then(|cents| i64::try_from(cents).ok())
        .ok_or_else(|| UseCaseError::Internal("share of a commission out of range".into()))?;
    if cents == 0 {
        return Err(UseCaseError::validation(
            "percentage",
            "Esta porcentagem dá menos de um centavo.",
        ));
    }
    Amount::new("percentage", cents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::cents;

    type Change = fn(&mut PartnerData);

    fn data(share: ShareInput) -> PartnerData {
        PartnerData {
            name: "Corretora Inventada".into(),
            creci: "f-12345".into(),
            creci_state: "GO".into(),
            share,
        }
    }

    fn of(commission: i64, percentage: &str) -> Result<Partner, UseCaseError> {
        Partner::new(
            data(ShareInput::Percentage(percentage.into())),
            cents(commission),
        )
    }

    fn field(result: Result<Partner, UseCaseError>) -> Option<String> {
        result.err().and_then(|error| error.body().error.field)
    }

    #[test]
    fn a_percentage_gives_whole_cents_and_half_a_cent_goes_up() {
        for (commission, percentage, share) in [
            (1_000_000, "40", 400_000),
            (1_000_000, "33.3333", 333_333),
            (1_000_001, "50", 500_001),
            (1, "50", 1),
            (3, "50", 2),
            (333, "33.33", 111),
            (Amount::MAX_CENTS, "100", Amount::MAX_CENTS),
            (Amount::MAX_CENTS, "99.9999", 99_999_899_999),
            (1_000_000, "0.0001", 1),
        ] {
            let partner = of(commission, percentage).unwrap();
            assert_eq!(partner.share.cents(), share, "{percentage} of {commission}");
            assert!(partner.percentage.is_some());
        }
    }

    #[test]
    fn the_share_is_at_least_one_cent_and_never_above_the_commission() {
        for (typed, expected) in [
            (1, None),
            (100_000, None),
            (100_001, Some("amount")),
            (0, Some("amount")),
            (-1, Some("amount")),
        ] {
            let result = Partner::new(data(ShareInput::Amount(typed)), cents(100_000));
            assert_eq!(field(result).as_deref(), expected, "{typed}");
        }
        for wrong in [
            "", "0", "100.0001", "101", "-5", "1e1", "40,5", "1.00001", "abc",
        ] {
            let result = of(100_000, wrong);
            assert_eq!(field(result).as_deref(), Some("percentage"), "{wrong}");
        }
        assert_eq!(field(of(1, "49.9999")).as_deref(), Some("percentage"));
    }

    #[test]
    fn a_partner_needs_a_name_and_a_creci_with_its_state() {
        let partner = of(100, "50").unwrap();
        assert_eq!(partner.creci, "F-12345");
        assert!(!format!("{partner:?}").contains("Inventada"));
        let changes: [(&str, Change); 6] = [
            ("name", |data| data.name = " ".into()),
            ("name", |data| data.name = "a".repeat(121)),
            ("creci", |data| data.creci = String::new()),
            ("creci", |data| data.creci = "sem número".into()),
            ("creci", |data| data.creci = "1".repeat(21)),
            ("creci_state", |data| data.creci_state = "XX".into()),
        ];
        for (expected, change) in changes {
            let mut wrong = data(ShareInput::Amount(1));
            change(&mut wrong);
            let result = Partner::new(wrong, cents(100));
            assert_eq!(field(result).as_deref(), Some(expected));
        }
    }
}
