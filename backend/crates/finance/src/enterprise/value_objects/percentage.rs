use rust_decimal::Decimal;

pub fn cut_percentage(part: i64, whole: i64) -> Decimal {
    let tenths = (i128::from(part) * 1_000).checked_div(i128::from(whole));
    Decimal::from_i128_with_scale(tenths.unwrap_or_default(), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_to_one_decimal_place_and_never_rounds_up() {
        for (part, whole, expected) in [
            (0, 1, "0.0"),
            (99_999, 125_000, "79.9"),
            (100_000, 125_000, "80.0"),
            (125_075, 125_000, "100.0"),
            (88_180, 65_000, "135.6"),
            (i64::MAX, 1, "922337203685477580700.0"),
            (1, 0, "0.0"),
        ] {
            assert_eq!(cut_percentage(part, whole).to_string(), expected);
        }
    }
}
