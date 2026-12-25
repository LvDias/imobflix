use std::collections::BTreeSet;

use time::Date;
use uuid::Uuid;

use crate::application::ports::{StuckBy, StuckProperty};

/// What the operation was already told today.
// shortcut: kept in memory, a restart of the API may tell the same day again. A table when there is more than one API.
#[derive(Default)]
pub struct StuckProperties {
    day: Option<Date>,
    told: BTreeSet<(Uuid, Uuid)>,
    failed: BTreeSet<(Uuid, Uuid)>,
}

fn key(property: &StuckProperty) -> (Uuid, Uuid) {
    (property.departure_id, property.property_id)
}

impl StuckProperties {
    /// Called in every run, also when none waits. All of them when one is new today, the new ones first, and none
    /// otherwise: a list that shrinks or comes and goes tells nothing more. An error of the system may pass by
    /// itself, so it only counts from the second run in a row. A run that `is_partial` could not read all that
    /// waits, and does not end the row of what it did not see.
    pub fn to_tell(
        &mut self,
        mut stuck: Vec<StuckProperty>,
        is_partial: bool,
        today: Date,
    ) -> Vec<StuckProperty> {
        let before = self.failed.clone();
        if !is_partial {
            self.failed.clear();
        }
        self.failed.extend(stuck.iter().map(key));
        stuck.retain(|one| one.by == StuckBy::File || before.contains(&key(one)));
        if self.day != Some(today) {
            self.day = Some(today);
            self.told.clear();
        }
        stuck.sort_unstable_by_key(|one| (self.told.contains(&key(one)), one.by, key(one)));
        if stuck
            .first()
            .is_none_or(|one| self.told.contains(&key(one)))
        {
            return Vec::new();
        }
        stuck
    }

    /// Only after the e-mail went out: one that did not is tried again in the next run.
    pub fn were_told(&mut self, stuck: &[StuckProperty]) {
        self.told.extend(stuck.iter().map(key));
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 10 - 20);

    fn waits(property: u128, by: StuckBy) -> StuckProperty {
        StuckProperty {
            departure_id: Uuid::from_u128(1),
            property_id: Uuid::from_u128(property),
            by,
        }
    }

    /// The e-mail goes out.
    fn tells(state: &mut StuckProperties, stuck: &[StuckProperty], day: Date) -> Vec<u128> {
        let told = state.to_tell(stuck.to_vec(), false, day);
        state.were_told(&told);
        told.iter().map(|one| one.property_id.as_u128()).collect()
    }

    #[test]
    fn only_a_new_property_tells_again_on_the_same_day() {
        let [a, b, c] = [1, 2, 3].map(|n| waits(n, StuckBy::File));
        let mut state = StuckProperties::default();
        assert_eq!(tells(&mut state, &[b, a], TODAY), [1, 2]);
        for same in [vec![a, b], vec![b], vec![], vec![a], vec![a, b]] {
            assert!(tells(&mut state, &same, TODAY).is_empty(), "{same:?}");
        }
        assert_eq!(tells(&mut state, &[a, b, c], TODAY), [3, 1, 2]);
        let tomorrow = TODAY.next_day().unwrap();
        assert_eq!(tells(&mut state, &[a], tomorrow), [1]);
    }

    #[test]
    fn an_error_of_the_system_tells_from_the_second_run_in_a_row() {
        let (error, file) = (waits(1, StuckBy::System), waits(2, StuckBy::File));
        let mut state = StuckProperties::default();
        assert_eq!(tells(&mut state, &[error, file], TODAY), [2]);
        assert!(tells(&mut state, &[], TODAY).is_empty());
        assert!(tells(&mut state, &[error], TODAY).is_empty());
        assert_eq!(tells(&mut state, &[error], TODAY), [1]);
        assert!(tells(&mut state, &[error], TODAY).is_empty());
    }

    #[test]
    fn an_e_mail_that_did_not_go_out_is_tried_again() {
        let mut state = StuckProperties::default();
        let stuck = vec![waits(1, StuckBy::File)];
        for _ in 0..2 {
            assert_eq!(state.to_tell(stuck.clone(), false, TODAY), stuck);
        }
    }

    #[test]
    fn a_run_that_could_not_read_what_waits_does_not_end_the_row() {
        let error = vec![waits(1, StuckBy::System)];
        let mut state = StuckProperties::default();
        assert!(state.to_tell(error.clone(), false, TODAY).is_empty());
        for _ in 0..2 {
            assert!(state.to_tell(Vec::new(), true, TODAY).is_empty());
        }
        assert_eq!(state.to_tell(error.clone(), false, TODAY), error);
    }

    #[test]
    fn a_missing_file_comes_before_an_error_of_the_system() {
        let (error, file) = (waits(1, StuckBy::System), waits(2, StuckBy::File));
        let mut state = StuckProperties::default();
        state.to_tell(vec![error], false, TODAY);
        assert_eq!(tells(&mut state, &[error, file], TODAY), [2, 1]);
    }
}
