use time::{Date, OffsetDateTime};
use uuid::Uuid;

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
}

impl PriceList {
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
}
