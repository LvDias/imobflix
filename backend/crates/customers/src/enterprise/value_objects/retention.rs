use time::{Date, Duration};

const YEARS: i32 = 5;

pub fn may_erase_from(closed_on: Date) -> Date {
    let year = closed_on.year() + YEARS;
    closed_on
        .replace_year(year)
        .or_else(|_| closed_on.saturating_add(Duration::DAY).replace_year(year))
        .unwrap_or(Date::MAX)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn five_whole_years_also_from_february_29() {
        for (closed_on, expected) in [
            (date!(2026 - 12 - 22), date!(2031 - 12 - 22)),
            (date!(2028 - 02 - 29), date!(2033 - 03 - 01)),
        ] {
            assert_eq!(may_erase_from(closed_on), expected);
        }
    }
}
