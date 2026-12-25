//! What a person records or changes in a month. Nothing here moves money.

use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::{
    MonthAmounts, MonthControl, MonthLedger, MonthRecords, MonthRefusal, MonthSheet, Receipt,
};
use crate::enterprise::entities::property::MAX_CENTS;
use crate::enterprise::entities::rental::{CHARGE, PRICE, Rental, YEARS};
use crate::enterprise::value_objects::{DeductionReason, MonthFeeKind, RentReceiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthChange {
    Receipt(Receipt),
    Return {
        returned_on: Date,
        amount_cents: i64,
    },
    Transfer {
        transferred_on: Date,
        amount_cents: i64,
        contact_id: Uuid,
        confirms_advance: bool,
    },
    Deduction {
        deducted_on: Date,
        amount_cents: i64,
        reason: DeductionReason,
        confirms_advance: bool,
    },
    Fee {
        received_on: Date,
        amount_cents: i64,
        kind: MonthFeeKind,
    },
    /// Of any kind, by its id.
    Removal(Uuid),
    Amounts {
        amounts: MonthAmounts,
        confirms_excess: bool,
    },
    /// As the page showed them.
    ContractAmounts(MonthAmounts),
    Dismissal,
    DismissalUndone,
}

impl MonthChange {
    /// As it is stored and audited.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Receipt(_) => "receipt",
            Self::Return { .. } => "return",
            Self::Transfer { .. } => "transfer",
            Self::Deduction { .. } => "deduction",
            Self::Fee { .. } => "fee",
            Self::Removal(_) => "removal",
            Self::Amounts { .. } => "amounts_changed",
            Self::ContractAmounts(_) => "contract_amounts_used",
            Self::Dismissal => "dismissed",
            Self::DismissalUndone => "dismissal_undone",
        }
    }

    /// The month is already as this leaves it: repeating it is not refused.
    pub fn is_done(&self, stored: Option<&MonthSheet>) -> bool {
        let is_dismissed = stored.is_some_and(|sheet| sheet.account.is_dismissed);
        match self {
            Self::Dismissal => is_dismissed,
            Self::DismissalUndone => !is_dismissed,
            _ => false,
        }
    }
}

/// What may be done in a month now, by who may change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthAction {
    Receipt,
    Return,
    Transfer,
    Deduction,
    Fee,
    ChangeAmounts,
    UseContractAmounts,
    Dismiss,
    UndoDismissal,
    RemoveRecord,
}

fn invalid<T>(field: &str, message: &str) -> Result<T, UseCaseError> {
    Err(UseCaseError::validation(field, message))
}

fn check_day(day: Date, today: Date) -> Result<(), UseCaseError> {
    if day.year() < *YEARS.start() {
        return invalid("on", "Informe uma data válida.");
    }
    match day > today {
        true => invalid("on", "Use hoje ou um dia que já passou."),
        false => Ok(()),
    }
}

fn check_amounts(before: &MonthAmounts, after: &MonthAmounts) -> Result<(), UseCaseError> {
    if after.rent_cents == 0 {
        return invalid("rent_cents", "Para não cobrar nada, use Dispensar o mês.");
    }
    if !(1..=MAX_CENTS).contains(&after.rent_cents) {
        return invalid("rent_cents", PRICE);
    }
    for (field, own, new) in [
        (
            "condominium_fee_cents",
            before.condominium_fee_cents,
            after.condominium_fee_cents,
        ),
        (
            "property_tax_cents",
            before.property_tax_cents,
            after.property_tax_cents,
        ),
    ] {
        match (own, new) {
            (None, Some(_)) => return invalid(field, "Este mês não tem este valor."),
            (Some(_), None) => return invalid(field, CHARGE),
            (_, Some(cents)) if !(0..=MAX_CENTS).contains(&cents) => {
                return invalid(field, CHARGE);
            }
            _ => {}
        }
    }
    match after.fee_cents {
        cents if cents < 0 => invalid("fee_cents", CHARGE),
        cents if cents > after.rent_cents => {
            invalid("fee_cents", "A taxa não pode passar do aluguel do mês.")
        }
        _ => Ok(()),
    }
}

/// `left` is what is missing in the whole rental, and what of it fits in the month.
fn check_brokerage(
    field: &str,
    amount_cents: i64,
    left: Option<[i64; 2]>,
) -> Result<(), UseCaseError> {
    match left {
        None => invalid(field, "O contrato não tem corretagem da locação."),
        Some([_, fits_cents]) if amount_cents > fits_cents => {
            let message = "Passa do que falta da corretagem da locação, ou do que cabe neste mês.";
            invalid("amount_cents", message)
        }
        Some(_) => Ok(()),
    }
}

impl MonthSheet {
    /// The amounts and the dismissal after it: a record is not in them, and the caller stores it. The caller
    /// holds the property, and the rental and the month are the ones of the page.
    pub fn change(
        &mut self,
        change: &MonthChange,
        (rental, ledger): (&Rental, &MonthLedger),
        today: Date,
    ) -> Result<Option<MonthRefusal>, UseCaseError> {
        if self.account.is_dismissed && !matches!(change, MonthChange::DismissalUndone) {
            return Err(UseCaseError::Refused(
                "Este mês foi dispensado. Desfaça a dispensa antes.".into(),
            ));
        }
        let control = &ledger.control;
        match *change {
            MonthChange::Receipt(receipt) => self.check_receipt(&receipt, today)?,
            MonthChange::Return {
                returned_on,
                amount_cents,
            } => {
                check_day(returned_on, today)?;
                if !(1..=MAX_CENTS).contains(&amount_cents) {
                    return invalid("amount_cents", PRICE);
                }
                if amount_cents > self.account.balance().excess_cents {
                    let message = "Passa do que foi pago a mais neste mês.";
                    return invalid("amount_cents", message);
                }
            }
            MonthChange::Transfer {
                transferred_on,
                amount_cents,
                contact_id,
                confirms_advance,
            } => {
                self.check_way(RentReceiver::Broker)?;
                check_day(transferred_on, today)?;
                if !(1..=MAX_CENTS).contains(&amount_cents) {
                    return invalid("amount_cents", PRICE);
                }
                if !rental.record().terms.landlord_ids.contains(&contact_id) {
                    return invalid("contact_id", "Escolha um proprietário desta locação.");
                }
                self.check_advance(amount_cents, confirms_advance)?;
            }
            MonthChange::Deduction {
                deducted_on,
                amount_cents,
                reason,
                confirms_advance,
            } => {
                self.check_way(RentReceiver::Broker)?;
                check_day(deducted_on, today)?;
                if !(1..=MAX_CENTS).contains(&amount_cents) {
                    return invalid("amount_cents", PRICE);
                }
                match reason {
                    DeductionReason::Brokerage => {
                        // Never above what there is to transfer, not even confirmed.
                        let left = ledger.brokerage(rental, &self.account);
                        check_brokerage("reason", amount_cents, left)?;
                    }
                    _ => self.check_advance(amount_cents, confirms_advance)?,
                }
            }
            MonthChange::Fee {
                received_on,
                amount_cents,
                kind,
            } => {
                self.check_way(RentReceiver::Landlord)?;
                check_day(received_on, today)?;
                if !(1..=MAX_CENTS).contains(&amount_cents) {
                    return invalid("amount_cents", PRICE);
                }
                match kind {
                    MonthFeeKind::Administration => {
                        if amount_cents > self.account.balance().fee_to_receive_cents {
                            let message = "Passa da taxa a receber neste mês.";
                            return invalid("amount_cents", message);
                        }
                    }
                    MonthFeeKind::Brokerage => {
                        let left = ledger.brokerage(rental, &self.account);
                        check_brokerage("fee_kind", amount_cents, left)?;
                    }
                }
            }
            MonthChange::Removal(id) => {
                if self.is_returned_without(id) {
                    return Ok(Some(MonthRefusal::ReceiptReturned));
                }
            }
            MonthChange::Amounts {
                amounts,
                confirms_excess,
            } => {
                check_amounts(&self.account.amounts, &amounts)?;
                if amounts.total_cents() < self.account.paid_cents() && !confirms_excess {
                    let message = "O valor fica menor do que o já pago, e a diferença vai ficar como pago a mais. Confirme.";
                    return invalid("confirms_excess", message);
                }
                self.account.amounts = amounts;
                self.see_contract(rental, control);
            }
            MonthChange::ContractAmounts(amounts) => {
                if self.by_contract(rental, control) != Some(amounts) {
                    return Ok(Some(MonthRefusal::MonthChanged));
                }
                self.account.amounts = amounts;
                self.see_contract(rental, control);
            }
            MonthChange::Dismissal => {
                if self.has_records() {
                    return Ok(Some(MonthRefusal::MonthHasRecords));
                }
                self.account.is_dismissed = true;
            }
            MonthChange::DismissalUndone => self.account.is_dismissed = false,
        }
        Ok(None)
    }

    pub fn actions(&self, rental: &Rental, ledger: &MonthLedger) -> Vec<MonthAction> {
        if self.account.is_dismissed {
            return vec![MonthAction::UndoDismissal];
        }
        let has_records = self.has_records();
        let is_ours = self.account.rent_receiver == RentReceiver::Broker;
        let brokerage = ledger.brokerage(rental, &self.account);
        let has_fee = self.account.balance().fee_to_receive_cents > 0
            || brokerage.is_some_and(|[missing_cents, _]| missing_cents > 0);
        [
            // Also in one already paid, for the late charges.
            (MonthAction::Receipt, true),
            (MonthAction::Return, self.account.balance().excess_cents > 0),
            (MonthAction::Transfer, is_ours),
            (MonthAction::Deduction, is_ours),
            (MonthAction::Fee, !is_ours && has_fee),
            (MonthAction::ChangeAmounts, true),
            (
                MonthAction::UseContractAmounts,
                self.by_contract(rental, &ledger.control).is_some(),
            ),
            (MonthAction::Dismiss, !has_records),
            (MonthAction::RemoveRecord, has_records),
        ]
        .into_iter()
        .filter_map(|(action, is_possible)| is_possible.then_some(action))
        .collect()
    }

    /// After somebody was anonymized: only what was recorded by mistake leaves, or it would hold the rental.
    pub fn actions_after_an_erasure(&self) -> Vec<MonthAction> {
        let removal = self.has_records().then_some(MonthAction::RemoveRecord);
        removal.into_iter().collect()
    }

    /// The way of the money of the month, which may not be the one of the contract any more.
    fn check_way(&self, rent_receiver: RentReceiver) -> Result<(), UseCaseError> {
        match self.account.rent_receiver {
            receiver if receiver == rent_receiver => Ok(()),
            RentReceiver::Broker => invalid(
                "kind",
                "Neste mês o aluguel passa por você, e a sua taxa já sai dele.",
            ),
            RentReceiver::Landlord => invalid(
                "kind",
                "Neste mês o inquilino paga direto ao proprietário, e não há repasse.",
            ),
        }
    }

    fn check_advance(&self, amount_cents: i64, is_confirmed: bool) -> Result<(), UseCaseError> {
        if amount_cents > self.account.balance().to_transfer_cents && !is_confirmed {
            let message =
                "Este valor passa do que há para repassar. O resto vai ficar como adiantado.";
            return invalid("confirms_advance", message);
        }
        Ok(())
    }

    fn has_records(&self) -> bool {
        self.account.records != MonthRecords::default()
    }

    /// Only who chose the amounts silences the notice of the contract: a receipt does not. A rental that is not
    /// managed has no amounts to compare.
    fn see_contract(&mut self, rental: &Rental, control: &MonthControl) {
        if rental.record().terms.management.is_some() {
            self.seen = MonthAmounts::by_contract(rental, control, self.month);
        }
    }

    fn check_receipt(&self, receipt: &Receipt, today: Date) -> Result<(), UseCaseError> {
        check_day(receipt.received_on, today)?;
        let missing_cents = self.account.balance().missing_cents;
        if !(0..=MAX_CENTS).contains(&receipt.late_charges_cents) {
            return invalid("late_charges_cents", CHARGE);
        }
        if receipt.amount_cents == 0 && receipt.late_charges_cents == 0 && missing_cents == 0 {
            let message = "Este mês já está pago. Informe a multa e os juros.";
            return invalid("late_charges_cents", message);
        }
        // The rent, the condominium and the tax together may be worth more than one record holds.
        if !(0..=MAX_CENTS).contains(&receipt.amount_cents)
            || receipt.amount_cents + receipt.late_charges_cents == 0
        {
            return invalid("amount_cents", PRICE);
        }
        if receipt.amount_cents > missing_cents {
            let message = "Passa do que falta neste mês. Se houver multa e juros, informe ao lado.";
            return invalid("amount_cents", message);
        }
        Ok(())
    }

    /// Whether the tenant got back more than what would be in excess without this receipt. One with only late
    /// charges changes no excess.
    fn is_returned_without(&self, record_id: Uuid) -> bool {
        let returned_cents = self.account.records.returned_cents;
        let mut receipts = self.account.records.receipts.iter();
        let removed = receipts.find(|receipt| receipt.id == record_id);
        removed.is_some_and(|receipt| {
            let left_cents = self.account.paid_cents() - receipt.amount_cents;
            receipt.amount_cents > 0
                && returned_cents > 0
                && left_cents < self.account.amounts.total_cents()
        })
    }
}
