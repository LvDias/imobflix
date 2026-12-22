use time::{Date, Duration};

pub fn in_year(birth_date: Date, year: i32) -> Date {
    birth_date
        .replace_year(year)
        .or_else(|_| (birth_date - Duration::DAY).replace_year(year))
        .unwrap_or(birth_date)
}

pub fn age(birth_date: Date, today: Date) -> i32 {
    let years = today.year() - birth_date.year();
    if in_year(birth_date, today.year()) > today {
        years - 1
    } else {
        years
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn age_changes_on_the_birthday_and_february_29_counts_on_the_28th_of_common_years() {
        for (birth_date, today, expected) in [
            (date!(1985 - 03 - 12), date!(2026 - 03 - 11), 40),
            (date!(1985 - 03 - 12), date!(2026 - 03 - 12), 41),
            (date!(2026 - 12 - 22), date!(2026 - 12 - 22), 0),
            (date!(2000 - 02 - 29), date!(2027 - 02 - 27), 26),
            (date!(2000 - 02 - 29), date!(2027 - 02 - 28), 27),
            (date!(2000 - 02 - 29), date!(2028 - 02 - 28), 27),
            (date!(2000 - 02 - 29), date!(2028 - 02 - 29), 28),
        ] {
            assert_eq!(age(birth_date, today), expected, "{birth_date} {today}");
        }
    }
}
