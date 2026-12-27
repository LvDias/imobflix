use shared_kernel::UseCaseError;
use time::macros::format_description;
use time::{Date, Duration};

/// Six whole weeks: the most that a month takes in a calendar.
const MAX_PERIOD: Duration = Duration::days(42);

/// Both days are in the period.
pub fn period(
    from: Option<String>,
    to: Option<String>,
) -> Result<Option<(Date, Date)>, UseCaseError> {
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    let (from, to) = (date("from", from)?, date("to", to)?);
    if to < from || to - from >= MAX_PERIOD {
        return Err(UseCaseError::validation(
            "to",
            "Parâmetros de consulta inválidos.",
        ));
    }
    Ok(Some((from, to)))
}

fn date(field: &str, value: Option<String>) -> Result<Date, UseCaseError> {
    let format = format_description!("[year]-[month]-[day]");
    value
        .and_then(|value| Date::parse(&value, format).ok())
        .ok_or_else(|| UseCaseError::validation(field, "Informe uma data válida."))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn takes_both_days_or_none_and_at_most_six_weeks() {
        let read = |from: Option<&str>, to: Option<&str>| {
            period(from.map(Into::into), to.map(Into::into)).ok()
        };
        assert_eq!(read(None, None), Some(None));
        for (from, to, expected) in [
            ("2026-12-22", "2026-12-22", date!(2026 - 12 - 22)),
            ("2026-12-27", "2027-02-06", date!(2027 - 02 - 06)),
        ] {
            let (_, last) = read(Some(from), Some(to)).unwrap().unwrap();
            assert_eq!(last, expected);
        }
        for (from, to) in [
            (Some("2026-12-22"), None),
            (None, Some("2026-12-22")),
            (Some("2026-12-22"), Some("2026-12-21")),
            (Some("2026-12-27"), Some("2027-02-07")),
            (Some("22/12/2026"), Some("2026-12-22")),
            (Some("2026-12-22"), Some("2027-02-29")),
        ] {
            assert_eq!(read(from, to), None, "{from:?} {to:?}");
        }
    }
}
