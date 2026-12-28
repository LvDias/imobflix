//! What happens to a rental after it is registered. Nothing here moves money.

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::{Date, Duration};
use uuid::Uuid;

use super::{
    Adjustment, CHARGE, Ending, MAX_CENTS, NOTICE_OF_END, PRICE, Rental, RentalRecord, RentalState,
    RentalTerms, YEARS, refuse,
};
use crate::enterprise::value_objects::rental_math::{
    Penalty, adjusted_rent, fits_a_vacation, is_early_adjustment,
};
use crate::enterprise::value_objects::{RentalField, RentalKind, text};

const ENDED: &str = "Esta locação já foi encerrada.";
/// The rental would be in force with who cannot end it by leaving the property.
pub const NOT_THE_OWNER: &str = "O proprietário desta locação não está mais neste imóvel. O encerramento não pode ser desfeito.";
const ERASED: &str = "Os dados de uma pessoa desta locação foram apagados, e ela não muda mais.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewRent {
    Percentage(Decimal),
    Agreed(i64),
}

pub struct AdjustmentForm {
    pub new_rent: NewRent,
    pub starts_on: Date,
    pub next_adjustment_on: Option<Date>,
    pub from_rent_cents: i64,
    pub confirms_lower_rent: bool,
    pub confirms_early_adjustment: bool,
}

pub struct EndingForm {
    pub ended_on: Date,
    pub reason: Option<String>,
    pub agreed_penalty_cents: Option<i64>,
}

/// What a person who may write can do now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RentalSteps {
    pub can_correct: bool,
    pub can_adjust: bool,
    pub can_undo_adjustment: bool,
    pub can_renew: bool,
    pub can_go_on_without_end: bool,
    pub can_end: bool,
    pub can_undo_ending: bool,
}

fn refused<T>(message: &str) -> Result<T, UseCaseError> {
    Err(UseCaseError::Refused(message.into()))
}

fn check_year(field: &str, date: Date) -> Result<(), UseCaseError> {
    match YEARS.contains(&date.year()) {
        true => Ok(()),
        false => refuse(field, "Informe uma data válida."),
    }
}

impl Rental {
    fn next(&self, expected_version: i64) -> Result<RentalRecord, UseCaseError> {
        if self.0.version != expected_version {
            return Err(UseCaseError::Conflict("property rental".into()));
        }
        Ok(RentalRecord {
            version: expected_version + 1,
            ..self.0.clone()
        })
    }

    fn next_in_force(&self, expected_version: i64) -> Result<RentalRecord, UseCaseError> {
        let next = self.next(expected_version)?;
        match self.0.ending {
            None => Ok(next),
            Some(_) => refused(ENDED),
        }
    }

    /// The one of the last adjustment, which may only start later.
    pub fn latest_rent(&self) -> i64 {
        let last = self.0.adjustments.last();
        last.map_or(self.0.terms.rent_cents, |one| one.new_rent_cents)
    }

    pub fn steps(&self, today: Date) -> RentalSteps {
        let record = &self.0;
        let is_in_force = record.ending.is_none();
        let ends_on = record.terms.ends_on.filter(|_| is_in_force);
        RentalSteps {
            can_correct: record.anonymized_parties == 0,
            can_adjust: is_in_force && record.terms.kind != RentalKind::Vacation,
            can_undo_adjustment: is_in_force && !record.adjustments.is_empty(),
            can_renew: ends_on.is_some_and(|end| end <= today + NOTICE_OF_END),
            can_go_on_without_end: self.state(today) == RentalState::EndPassed,
            can_end: is_in_force && record.terms.starts_on <= today,
            can_undo_ending: !is_in_force
                && record.is_last
                && record.is_of_the_owners
                && record.anonymized_parties == 0
                && !record.terms.has_both_sides(),
        }
    }

    /// Only to fix a mistake. With an adjustment, the rent sent has to be the one of today, or the last
    /// one of a rental that ended, which the page shows, and stays as it is.
    pub fn corrected(
        &self,
        expected_version: i64,
        terms: RentalTerms,
        new_ended_on: Option<Date>,
        confirms_new_ended_on: bool,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.next(expected_version)?;
        if next.anonymized_parties > 0 {
            return refused(ERASED);
        }
        let before = &self.0.terms;
        let mut terms = terms.checked()?;
        if terms.kind == RentalKind::Vacation {
            let went_on = before.kind == RentalKind::Vacation && before.ends_on.is_none();
            if terms.ends_on.is_none() && !went_on {
                return refuse("ends_on", "Informe o fim da locação de temporada.");
            }
            if !next.adjustments.is_empty() {
                return refuse("kind", "A locação de temporada não tem reajuste.");
            }
        }
        if let Some(first) = next.adjustments.first() {
            if terms.rent_cents != self.rent_on(today) {
                let message = "O aluguel já foi reajustado. Use Reajustar ou desfaça o reajuste.";
                return refuse("rent_cents", message);
            }
            terms.rent_cents = before.rent_cents;
            if terms.starts_on > first.starts_on {
                return refuse("starts_on", "Há um reajuste antes desta data.");
            }
        }
        let was_renewed = next.term_started_on != before.starts_on;
        let term_started_on = match was_renewed {
            true => next.term_started_on,
            false => terms.starts_on,
        };
        if terms.starts_on > term_started_on {
            return refuse("starts_on", "Esta locação foi renovada antes desta data.");
        }
        if terms.ends_on.is_some_and(|end| end < term_started_on) {
            return refuse("ends_on", "Esta locação foi renovada depois desta data.");
        }
        let ending = self.corrected_ending(
            [terms.starts_on, term_started_on],
            terms.ends_on,
            new_ended_on,
            confirms_new_ended_on,
            today,
        )?;
        Ok(Self(RentalRecord {
            is_renewal_dismissed: next.is_renewal_dismissed && terms.ends_on == before.ends_on,
            terms,
            term_started_on,
            ending,
            ..next
        }))
    }

    fn corrected_ending(
        &self,
        [starts_on, term_started_on]: [Date; 2],
        ends_on: Option<Date>,
        new_ended_on: Option<Date>,
        confirms_new_ended_on: bool,
        today: Date,
    ) -> Result<Option<Ending>, UseCaseError> {
        let Some(ending) = &self.0.ending else {
            return match new_ended_on {
                None => Ok(None),
                Some(_) => refuse("ended_on", "Esta locação não foi encerrada."),
            };
        };
        let ended_on = new_ended_on.unwrap_or(ending.ended_on);
        if ended_on != ending.ended_on && !confirms_new_ended_on {
            return refuse("confirms_new_ended_on", "Confirme a nova data.");
        }
        check_ended_on(ended_on, starts_on, today)?;
        let penalty = ending.penalty.and_then(|[agreed, _]| {
            let penalty = Penalty::of(agreed, [term_started_on, ends_on?], ended_on)?;
            Some([agreed, penalty.cents])
        });
        Ok(Some(Ending {
            ended_on,
            reason: ending.reason.clone(),
            penalty,
        }))
    }

    pub fn adjusted(
        &self,
        expected_version: i64,
        id: Uuid,
        form: AdjustmentForm,
    ) -> Result<Self, UseCaseError> {
        let mut next = self.next_in_force(expected_version)?;
        if next.terms.kind == RentalKind::Vacation {
            return refused("A locação de temporada não tem reajuste.");
        }
        let old_rent_cents = self.latest_rent();
        if form.from_rent_cents != old_rent_cents {
            return Err(UseCaseError::Conflict("property rental".into()));
        }
        check_year("starts_on", form.starts_on)?;
        if form.starts_on < next.terms.starts_on {
            return refuse("starts_on", "Esta data não pode ser antes do início.");
        }
        let last = next.adjustments.last().map(|one| one.starts_on);
        if last.is_some_and(|last| form.starts_on <= last) {
            return refuse("starts_on", "Escolha uma data depois do último reajuste.");
        }
        if let Some(date) = form.next_adjustment_on {
            check_year("next_adjustment_on", date)?;
            if date <= form.starts_on {
                return refuse(
                    "next_adjustment_on",
                    "Escolha uma data depois deste reajuste.",
                );
            }
        }
        let (field, percentage, new_rent_cents) = match form.new_rent {
            NewRent::Percentage(percentage) => (
                "percentage",
                Some(percentage),
                adjusted_rent(old_rent_cents, percentage),
            ),
            NewRent::Agreed(cents) => ("agreed_rent_cents", None, Some(cents)),
        };
        let Some(new_rent_cents) = new_rent_cents.filter(|cents| (1..=MAX_CENTS).contains(cents))
        else {
            return refuse(field, PRICE);
        };
        if new_rent_cents == old_rent_cents {
            return refuse(field, "O aluguel ficaria igual ao de hoje.");
        }
        if new_rent_cents < old_rent_cents && !form.confirms_lower_rent {
            return refuse(
                "confirms_lower_rent",
                "Confirme que o aluguel vai diminuir.",
            );
        }
        let counted_from = last.unwrap_or(next.terms.starts_on);
        let is_early = percentage.is_some() && is_early_adjustment(counted_from, form.starts_on);
        if is_early && !form.confirms_early_adjustment {
            return refuse(
                "confirms_early_adjustment",
                "Confirme o reajuste com menos de um ano.",
            );
        }
        next.adjustments.push(Adjustment {
            id,
            old_rent_cents,
            new_rent_cents,
            percentage,
            starts_on: form.starts_on,
            previous_adjustment_on: next.terms.next_adjustment_on,
        });
        next.terms.next_adjustment_on = form.next_adjustment_on;
        Ok(Self(next))
    }

    /// Only the last one.
    pub fn without_adjustment(
        &self,
        expected_version: i64,
        id: Uuid,
    ) -> Result<Self, UseCaseError> {
        let mut next = self.next_in_force(expected_version)?;
        let Some(undone) = next.adjustments.pop_if(|last| last.id == id) else {
            return refused("Só o último reajuste pode ser desfeito.");
        };
        next.terms.next_adjustment_on = undone.previous_adjustment_on;
        Ok(Self(next))
    }

    pub fn renewed(
        &self,
        expected_version: i64,
        ends_on: Date,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.next_in_force(expected_version)?;
        let Some(current) = next.terms.ends_on else {
            return refused("Esta locação não tem prazo para renovar.");
        };
        if current > today + NOTICE_OF_END {
            return refused("A locação pode ser renovada a partir de 60 dias antes do fim.");
        }
        check_year("ends_on", ends_on)?;
        if ends_on <= current {
            return refuse("ends_on", "O novo fim precisa ser depois do atual.");
        }
        let is_vacation = next.terms.kind == RentalKind::Vacation;
        if is_vacation && !fits_a_vacation(next.terms.starts_on, ends_on) {
            return refuse("ends_on", "A locação de temporada tem no máximo 90 dias.");
        }
        Ok(Self(RentalRecord {
            terms: RentalTerms {
                ends_on: Some(ends_on),
                ..next.terms
            },
            term_started_on: current + Duration::DAY,
            is_renewal_dismissed: false,
            ..next
        }))
    }

    pub fn without_end(&self, expected_version: i64, today: Date) -> Result<Self, UseCaseError> {
        let next = self.next_in_force(expected_version)?;
        if self.state(today) != RentalState::EndPassed {
            return refused("A locação só segue sem prazo depois que o prazo dela termina.");
        }
        Ok(Self(RentalRecord {
            terms: RentalTerms {
                ends_on: None,
                ..next.terms
            },
            is_renewal_dismissed: false,
            ..next
        }))
    }

    /// Only a calculation. Empty without an end, and from the end on.
    pub fn penalty(
        &self,
        agreed_cents: i64,
        ended_on: Date,
        today: Date,
    ) -> Result<Option<Penalty>, UseCaseError> {
        if self.0.ending.is_some() {
            return refused(ENDED);
        }
        check_ended_on(ended_on, self.0.terms.starts_on, today)?;
        if !(0..=MAX_CENTS).contains(&agreed_cents) {
            return refuse("agreed_penalty_cents", CHARGE);
        }
        let term = self
            .0
            .terms
            .ends_on
            .map(|end| [self.0.term_started_on, end]);
        Ok(term.and_then(|term| Penalty::of(agreed_cents, term, ended_on)))
    }

    pub fn ended(
        &self,
        expected_version: i64,
        form: EndingForm,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.next_in_force(expected_version)?;
        check_ended_on(form.ended_on, next.terms.starts_on, today)?;
        let reason = text::paragraph("reason", form.reason, 500)?;
        let penalty = match form.agreed_penalty_cents {
            None => None,
            Some(agreed) => match self.penalty(agreed, form.ended_on, today)? {
                Some(penalty) => Some([agreed, penalty.cents]),
                None => {
                    let message = "Só há multa quando a locação acaba antes do prazo.";
                    return refuse("agreed_penalty_cents", message);
                }
            },
        };
        Ok(Self(RentalRecord {
            ending: Some(Ending {
                ended_on: form.ended_on,
                reason,
                penalty,
            }),
            ..next
        }))
    }

    /// Whoever saves still checks its people and its property.
    pub fn without_ending(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        let next = self.next(expected_version)?;
        if next.ending.is_none() {
            return refused("Esta locação está em vigor.");
        }
        if next.anonymized_parties > 0 {
            return refused(ERASED);
        }
        if !next.is_last {
            return refused("Outra locação já foi registrada neste imóvel.");
        }
        if !next.is_of_the_owners {
            return refused(NOT_THE_OWNER);
        }
        if next.terms.has_both_sides() {
            return refused(
                "A mesma pessoa está como proprietário e inquilino nesta locação. Corrija as pessoas antes de desfazer o encerramento.",
            );
        }
        Ok(Self(RentalRecord {
            ending: None,
            ..next
        }))
    }

    pub fn without_renewal_notice(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        Ok(Self(RentalRecord {
            is_renewal_dismissed: true,
            ..self.next_in_force(expected_version)?
        }))
    }

    /// What a correction changed, only by name.
    pub fn changed_fields(&self, after: &Self) -> Vec<RentalField> {
        let (old, new) = (&self.0.terms, &after.0.terms);
        let ended_on = |record: &RentalRecord| record.ending.as_ref().map(|one| one.ended_on);
        let same = |one: &[Uuid], other: &[Uuid]| {
            one.len() == other.len() && one.iter().all(|id| other.contains(id))
        };
        [
            (RentalField::Kind, old.kind != new.kind),
            (
                RentalField::Landlords,
                !same(&old.landlord_ids, &new.landlord_ids),
            ),
            (RentalField::LandlordShares, old.shares() != new.shares()),
            (
                RentalField::Tenants,
                !same(&old.tenant_ids, &new.tenant_ids),
            ),
            (
                RentalField::Guarantors,
                !same(&old.guarantor_ids, &new.guarantor_ids),
            ),
            (RentalField::Start, old.starts_on != new.starts_on),
            (RentalField::End, old.ends_on != new.ends_on),
            (RentalField::Rent, old.rent_cents != new.rent_cents),
            (
                RentalField::CondominiumFee,
                old.condominium_fee_cents != new.condominium_fee_cents,
            ),
            (
                RentalField::PropertyTax,
                old.property_tax_cents != new.property_tax_cents,
            ),
            (RentalField::DueDay, old.due_day != new.due_day),
            (RentalField::Guarantee, old.guarantee != new.guarantee),
            (
                RentalField::GuaranteeEnd,
                old.guarantee_ends_on != new.guarantee_ends_on,
            ),
            (
                RentalField::AdjustmentIndex,
                old.adjustment_index != new.adjustment_index,
            ),
            (
                RentalField::NextAdjustment,
                old.next_adjustment_on != new.next_adjustment_on,
            ),
            (RentalField::Management, old.management != new.management),
            (
                RentalField::Brokerage,
                old.brokerage_cents != new.brokerage_cents,
            ),
            (
                RentalField::EndedOn,
                ended_on(&self.0) != ended_on(&after.0),
            ),
        ]
        .into_iter()
        .filter_map(|(field, is_changed)| is_changed.then_some(field))
        .collect()
    }
}

fn check_ended_on(ended_on: Date, starts_on: Date, today: Date) -> Result<(), UseCaseError> {
    if ended_on > today {
        return refuse("ended_on", "Informe uma data de hoje ou antes.");
    }
    if ended_on < starts_on {
        return refuse("ended_on", "Esta data não pode ser antes do início.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::super::Management;
    use super::super::tests::{rental, terms};
    use super::*;
    use crate::enterprise::value_objects::RentReceiver;
    use crate::enterprise::value_objects::rental_math::adjustment_percentage;

    const TODAY: Date = date!(2028 - 01 - 15);

    fn saved(change: impl FnOnce(&mut RentalTerms)) -> Rental {
        let mut changed = terms();
        change(&mut changed);
        rental(changed).unwrap()
    }

    fn percentage(value: &str, starts_on: Date) -> AdjustmentForm {
        AdjustmentForm {
            new_rent: NewRent::Percentage(adjustment_percentage(value).unwrap()),
            starts_on,
            next_adjustment_on: None,
            from_rent_cents: 250_000,
            confirms_lower_rent: false,
            confirms_early_adjustment: false,
        }
    }

    fn agreed(cents: i64, starts_on: Date) -> AdjustmentForm {
        AdjustmentForm {
            new_rent: NewRent::Agreed(cents),
            ..percentage("1", starts_on)
        }
    }

    fn what<T>(result: Result<T, UseCaseError>) -> String {
        let error = result.err().unwrap();
        let body = error.body().error;
        body.field.unwrap_or(body.code.into())
    }

    fn adjust(rental: &Rental, form: AdjustmentForm) -> Result<Rental, UseCaseError> {
        rental.adjusted(rental.record().version, Uuid::now_v7(), form)
    }

    fn ending(ended_on: Date, agreed_penalty_cents: Option<i64>) -> EndingForm {
        EndingForm {
            ended_on,
            reason: None,
            agreed_penalty_cents,
        }
    }

    #[test]
    fn an_adjustment_counts_from_its_day_and_gives_back_what_was_there() {
        let before = saved(|terms| terms.next_adjustment_on = Some(date!(2028 - 01 - 01)));
        let form = AdjustmentForm {
            next_adjustment_on: Some(date!(2029 - 02 - 01)),
            ..percentage("4.82", date!(2028 - 02 - 01))
        };
        let after = adjust(&before, form).unwrap();
        assert_eq!(after.latest_rent(), 262_050);
        assert_eq!(after.rent_on(date!(2028 - 01 - 31)), 250_000);
        assert_eq!(after.rent_on(date!(2028 - 02 - 01)), 262_050);
        assert_eq!(after.record().version, 2);
        let next = after.record().terms.next_adjustment_on;
        assert_eq!(next, Some(date!(2029 - 02 - 01)));

        assert_eq!(what(after.without_adjustment(2, Uuid::now_v7())), "refused");
        let id = after.record().adjustments[0].id;
        let undone = after.without_adjustment(2, id).unwrap();
        assert_eq!(undone.latest_rent(), 250_000);
        let next = undone.record().terms.next_adjustment_on;
        assert_eq!(next, Some(date!(2028 - 01 - 01)));
    }

    #[test]
    fn a_lower_rent_and_an_early_percentage_are_confirmed_each_in_its_field() {
        let before = saved(|_| {});
        let (early, late) = (date!(2027 - 12 - 31), date!(2028 - 01 - 01));
        assert_eq!(
            what(adjust(&before, percentage("-1", late))),
            "confirms_lower_rent"
        );
        let form = AdjustmentForm {
            confirms_lower_rent: true,
            ..percentage("-1", late)
        };
        assert_eq!(adjust(&before, form).unwrap().latest_rent(), 247_500);
        assert_eq!(
            what(adjust(&before, percentage("1", early))),
            "confirms_early_adjustment"
        );
        let form = AdjustmentForm {
            confirms_early_adjustment: true,
            ..percentage("1", early)
        };
        assert!(adjust(&before, form).is_ok());
        assert!(adjust(&before, agreed(300_000, early)).is_ok());
    }

    #[test]
    fn an_adjustment_that_does_not_fit_is_refused() {
        let before = saved(|_| {});
        let late = date!(2028 - 01 - 01);
        for (form, expected) in [
            (agreed(0, late), "agreed_rent_cents"),
            (agreed(250_000, late), "agreed_rent_cents"),
            (percentage("0.0001", late), "percentage"),
            (agreed(1, date!(2026 - 12 - 31)), "starts_on"),
            (
                AdjustmentForm {
                    next_adjustment_on: Some(late),
                    ..agreed(300_000, late)
                },
                "next_adjustment_on",
            ),
            (
                AdjustmentForm {
                    from_rent_cents: 249_999,
                    ..agreed(300_000, late)
                },
                "conflict",
            ),
        ] {
            assert_eq!(what(adjust(&before, form)), expected);
        }
        let after = adjust(&before, agreed(300_000, late)).unwrap();
        let again = AdjustmentForm {
            from_rent_cents: 300_000,
            ..agreed(310_000, late)
        };
        assert_eq!(what(adjust(&after, again)), "starts_on");

        let vacation = saved(|terms| {
            terms.kind = RentalKind::Vacation;
            terms.ends_on = Some(terms.starts_on);
        });
        assert_eq!(what(adjust(&vacation, agreed(300_000, late))), "refused");
    }

    #[test]
    fn a_renewal_starts_a_term_the_day_after_the_end() {
        let before = saved(|_| {});
        let end = date!(2029 - 06 - 30);
        let new_end = date!(2031 - 12 - 30);
        let early = date!(2029 - 04 - 30);
        assert!(!before.steps(early).can_renew);
        assert_eq!(what(before.renewed(1, new_end, early)), "refused");
        let from = date!(2029 - 05 - 01);
        assert!(before.steps(from).can_renew);
        assert_eq!(what(before.renewed(1, end, from)), "ends_on");

        let after = before.renewed(1, new_end, from).unwrap();
        assert_eq!(after.record().term_started_on, date!(2029 - 07 - 01));
        assert_eq!(after.record().terms.starts_on, date!(2027 - 01 - 01));
        // Of 30 months from the renewal, 18 are left.
        let today = date!(2030 - 07 - 01);
        let penalty = after.penalty(750_000, date!(2030 - 06 - 30), today);
        assert_eq!(penalty.unwrap().unwrap().cents, 450_000);
    }

    #[test]
    fn a_vacation_is_not_renewed_past_90_days_but_goes_on_without_an_end() {
        let vacation = saved(|terms| {
            terms.kind = RentalKind::Vacation;
            terms.ends_on = Some(date!(2027 - 03 - 01));
        });
        let today = date!(2027 - 03 - 02);
        let renewed = |ends_on| vacation.renewed(1, ends_on, today);
        assert!(renewed(date!(2027 - 03 - 31)).is_ok());
        assert_eq!(what(renewed(date!(2027 - 04 - 01))), "ends_on");

        let last_day = date!(2027 - 03 - 01);
        assert_eq!(what(vacation.without_end(1, last_day)), "refused");
        let after = vacation.without_end(1, today).unwrap();
        assert_eq!(after.record().terms.ends_on, None);
        assert_eq!(what(after.renewed(2, TODAY, today)), "refused");
        // It is still corrected, with the end that it does not have.
        let terms = after.record().terms.clone();
        assert!(after.corrected(2, terms, None, false, today).is_ok());
    }

    #[test]
    fn the_penalty_is_only_of_who_leaves_before_the_end() {
        let before = saved(|_| {});
        let after_12_months = date!(2027 - 12 - 31);
        let ended = before.ended(1, ending(after_12_months, Some(750_000)), TODAY);
        let ended = ended.unwrap();
        let penalty = ended.record().ending.as_ref().unwrap().penalty;
        assert_eq!(penalty, Some([750_000, 450_000]));

        let endless = saved(|terms| terms.ends_on = None);
        let none = endless.penalty(750_000, after_12_months, TODAY);
        assert_eq!(none.unwrap(), None);
        for (rental, form, expected) in [
            (
                &endless,
                ending(TODAY, Some(750_000)),
                "agreed_penalty_cents",
            ),
            (&before, ending(TODAY, Some(-1)), "agreed_penalty_cents"),
            (&before, ending(TODAY + Duration::DAY, None), "ended_on"),
            (&before, ending(date!(2026 - 12 - 31), None), "ended_on"),
        ] {
            assert_eq!(what(rental.ended(1, form, TODAY)), expected);
        }
        assert_eq!(what(ended.ended(2, ending(TODAY, None), TODAY)), "refused");
        assert_eq!(what(ended.ended(1, ending(TODAY, None), TODAY)), "conflict");
    }

    #[test]
    fn an_ending_is_undone_only_while_nothing_came_after_it() {
        let before = saved(|_| {});
        assert_eq!(what(before.without_ending(1)), "refused");
        let ended = before.ended(1, ending(TODAY, None), TODAY).unwrap();
        assert!(ended.steps(TODAY).can_undo_ending);
        assert!(ended.without_ending(2).unwrap().steps(TODAY).can_end);
        for changed in [
            RentalRecord {
                is_last: false,
                ..ended.record().clone()
            },
            RentalRecord {
                is_of_the_owners: false,
                ..ended.record().clone()
            },
            RentalRecord {
                anonymized_parties: 1,
                ..ended.record().clone()
            },
            // Two records of the same person were merged after it ended.
            RentalRecord {
                terms: RentalTerms {
                    tenant_ids: ended.record().terms.landlord_ids.clone(),
                    ..ended.record().terms.clone()
                },
                ..ended.record().clone()
            },
        ] {
            let changed = Rental::restore(changed);
            assert!(!changed.steps(TODAY).can_undo_ending);
            assert_eq!(what(changed.without_ending(2)), "refused");
        }
    }

    #[test]
    fn a_correction_of_the_day_it_ended_is_confirmed_and_counts_the_penalty_again() {
        let first = ending(date!(2027 - 12 - 31), Some(750_000));
        let ended = saved(|_| {}).ended(1, first, TODAY).unwrap();
        let correct = |day, confirms| ended.corrected(2, terms_of(&ended), day, confirms, TODAY);
        let day = date!(2027 - 06 - 30);
        assert_eq!(what(correct(Some(day), false)), "confirms_new_ended_on");
        assert_eq!(what(correct(Some(TODAY + Duration::DAY), true)), "ended_on");
        let after = correct(Some(day), true).unwrap();
        let ending = after.record().ending.as_ref().unwrap();
        assert_eq!(ending.penalty, Some([750_000, 600_000]));
        assert_eq!(ended.changed_fields(&after), [RentalField::EndedOn]);

        let same = correct(None, false).unwrap();
        assert!(ended.changed_fields(&same).is_empty());
        let open = saved(|_| {});
        let refused = open.corrected(1, terms_of(&open), Some(day), true, TODAY);
        assert_eq!(what(refused), "ended_on");
    }

    fn terms_of(rental: &Rental) -> RentalTerms {
        rental.record().terms.clone()
    }

    #[test]
    fn a_correction_keeps_what_the_adjustments_and_the_renewal_need() {
        let before = saved(|_| {});
        let adjusted = adjust(&before, agreed(300_000, date!(2028 - 01 - 01))).unwrap();
        let correct = |change: &dyn Fn(&mut RentalTerms)| {
            let mut terms = terms_of(&adjusted);
            terms.rent_cents = 300_000;
            change(&mut terms);
            adjusted.corrected(2, terms, None, false, TODAY)
        };
        let after = correct(&|terms| terms.due_day = 10).unwrap();
        assert_eq!(after.record().terms.rent_cents, 250_000);
        assert_eq!(after.latest_rent(), 300_000);
        assert_eq!(adjusted.changed_fields(&after), [RentalField::DueDay]);
        assert_eq!(
            what(correct(&|terms| terms.rent_cents = 250_000)),
            "rent_cents"
        );
        let late = date!(2028 - 01 - 02);
        assert_eq!(what(correct(&|terms| terms.starts_on = late)), "starts_on");

        let renewed = before
            .renewed(1, date!(2031 - 12 - 30), date!(2029 - 06 - 30))
            .unwrap();
        let mut terms = terms_of(&renewed);
        terms.ends_on = Some(date!(2029 - 06 - 30));
        let refused = renewed.corrected(2, terms, None, false, TODAY);
        assert_eq!(what(refused), "ends_on");
    }

    #[test]
    fn a_correction_says_that_the_percentages_changed_whatever_their_order() {
        let ids = [1, 2].map(Uuid::from_u128);
        let before = saved(|terms| {
            terms.landlord_ids = ids.to_vec();
            terms.management = Some(Management {
                rent_receiver: RentReceiver::Broker,
                fee: None,
                transfer_day: None,
            });
            terms.landlord_shares = Some([60, 40].map(Decimal::from).to_vec());
        });
        let changed = |[one, other]: [Uuid; 2], shares: Option<[i64; 2]>| {
            let mut terms = terms_of(&before);
            terms.landlord_ids = vec![one, other];
            terms.landlord_shares = shares.map(|shares| shares.map(Decimal::from).to_vec());
            let after = before.corrected(1, terms, None, false, TODAY).unwrap();
            before.changed_fields(&after)
        };
        let [first, second] = ids;
        assert!(changed([second, first], Some([40, 60])).is_empty());
        for (order, shares) in [
            ([first, second], Some([40, 60])),
            ([second, first], Some([60, 40])),
            ([first, second], None),
        ] {
            assert_eq!(changed(order, shares), [RentalField::LandlordShares]);
        }
    }

    #[test]
    fn the_notice_of_the_renewal_comes_back_when_the_end_changes() {
        let before = saved(|terms| terms.kind = RentalKind::Commercial);
        let today = date!(2028 - 07 - 01);
        assert_eq!(before.notices(today).len(), 1);
        let dismissed = before.without_renewal_notice(1).unwrap();
        assert!(dismissed.notices(today).is_empty());
        let mut terms = terms_of(&dismissed);
        terms.due_day = 10;
        let same_end = dismissed.corrected(2, terms.clone(), None, false, today);
        assert!(same_end.unwrap().notices(today).is_empty());
        terms.ends_on = Some(date!(2029 - 05 - 31));
        let new_end = dismissed.corrected(2, terms, None, false, today);
        assert_eq!(new_end.unwrap().notices(today).len(), 1);
    }
}
