use std::fmt;

use shared_kernel::UseCaseError;

const AREA_CODES: [&str; 67] = [
    "11", "12", "13", "14", "15", "16", "17", "18", "19", "21", "22", "24", "27", "28", "31", "32",
    "33", "34", "35", "37", "38", "41", "42", "43", "44", "45", "46", "47", "48", "49", "51", "53",
    "54", "55", "61", "62", "63", "64", "65", "66", "67", "68", "69", "71", "73", "74", "75", "77",
    "79", "81", "82", "83", "84", "85", "86", "87", "88", "89", "91", "92", "93", "94", "95", "96",
    "97", "98", "99",
];

#[derive(Clone, PartialEq, Eq)]
pub struct Phone(String);

impl Phone {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        national_number(value.trim())
            .map(|national| Self(format!("+55{national}")))
            .ok_or_else(|| {
                UseCaseError::validation("phone", "Informe um celular do Brasil com DDD.")
            })
    }

    pub fn restore(e164: String) -> Self {
        Self(e164)
    }

    pub fn as_e164(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Phone(..)")
    }
}

fn national_number(value: &str) -> Option<String> {
    let (international, rest) = match value.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if !rest
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '.' | '(' | ')'))
    {
        return None;
    }
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    let national = match (international, digits.len()) {
        (_, 13) => digits.strip_prefix("55")?,
        (false, 11) => digits.as_str(),
        _ => return None,
    };
    let (area, subscriber) = national.split_at_checked(2)?;
    (AREA_CODES.contains(&area) && subscriber.starts_with('9')).then(|| national.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazilian_mobiles_are_stored_in_e164() {
        for value in [
            "62900000000",
            "(62) 90000-0000",
            "5562900000000",
            "+55 (62) 90000-0000",
            " 62 90000.0000 ",
        ] {
            assert_eq!(Phone::parse(value).unwrap().as_e164(), "+5562900000000");
        }
        assert_eq!(
            Phone::parse("55900000000").unwrap().as_e164(),
            "+5555900000000"
        );
    }

    #[test]
    fn anything_else_returns_422_on_phone() {
        for value in [
            "",
            "+",
            "900000000",
            "6230000000",
            "62300000000",
            "20900000000",
            "00900000000",
            "+62900000000",
            "+14155550100",
            "+1 415 900 00000",
            "+351 912 345 678",
            "+5562900000000000",
            "62 90000-0000 ramal 2",
            "٦٢٩٠٠٠٠٠٠٠٠",
        ] {
            let error = Phone::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("phone"), "{value:?}");
            assert_eq!(error.message, "Informe um celular do Brasil com DDD.");
        }
    }

    #[test]
    fn debug_hides_the_number() {
        assert!(!format!("{:?}", Phone::parse("62900000000").unwrap()).contains('9'));
    }
}
