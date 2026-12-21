use time::OffsetDateTime;

#[allow(clippy::disallowed_methods)]
pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc().truncate_to_microsecond()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_drops_sub_microsecond_digits() {
        assert_eq!(now().nanosecond() % 1_000, 0);
    }
}
