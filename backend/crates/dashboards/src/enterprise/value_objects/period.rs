/// Kept as it was chosen, never as dates: in January the card moves on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    ThisMonth,
    LastMonth,
    ThisYear,
    Last12Months,
    Month { year: u16, month: u8 },
}

impl Period {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "this_month" => Self::ThisMonth,
            "last_month" => Self::LastMonth,
            "this_year" => Self::ThisYear,
            "last_12_months" => Self::Last12Months,
            _ => {
                let (year, month) = text.split_once('-')?;
                let is_written_as_a_month = year.len() == 4
                    && month.len() == 2
                    && [year, month]
                        .concat()
                        .bytes()
                        .all(|byte| byte.is_ascii_digit());
                if !is_written_as_a_month {
                    return None;
                }
                let (year, month) = (year.parse().ok()?, month.parse().ok()?);
                if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) {
                    return None;
                }
                Self::Month { year, month }
            }
        })
    }

    pub fn is_one_month(self) -> bool {
        matches!(self, Self::ThisMonth | Self::LastMonth | Self::Month { .. })
    }
}

impl std::fmt::Display for Period {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ThisMonth => f.write_str("this_month"),
            Self::LastMonth => f.write_str("last_month"),
            Self::ThisYear => f.write_str("this_year"),
            Self::Last12Months => f.write_str("last_12_months"),
            Self::Month { year, month } => write!(f, "{year:04}-{month:02}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_is_one_of_the_choices_or_a_month() {
        for text in [
            "this_month",
            "last_month",
            "this_year",
            "last_12_months",
            "2026-05",
        ] {
            assert_eq!(Period::parse(text).unwrap().to_string(), text);
        }
        for text in [
            "",
            "2026",
            "2026-13",
            "2026-00",
            "2026-5",
            "+026-05",
            "1999-01",
            "2101-01",
            "2026-05-01",
        ] {
            assert_eq!(Period::parse(text), None, "{text}");
        }
    }
}
