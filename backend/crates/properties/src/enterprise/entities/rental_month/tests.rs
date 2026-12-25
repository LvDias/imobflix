use rust_decimal::Decimal;
use shared_kernel::clock;
use time::macros::date;
use uuid::Uuid;

use super::*;
use crate::enterprise::entities::{Adjustment, Ending, Management, RentalRecord};
use crate::enterprise::value_objects::RentalKind;

/// The one of the table of the spec: R$ 2.500,00, due on day 10, 10% over the rent, transfer on day 15.
fn rental(starts_on: Date, change: impl FnOnce(&mut RentalRecord)) -> Rental {
    let mut record = RentalRecord {
        id: Uuid::now_v7(),
        workspace_id: Uuid::now_v7(),
        property_id: Uuid::now_v7(),
        action_id: Uuid::now_v7(),
        terms: RentalTerms {
            kind: RentalKind::Residential,
            landlord_ids: vec![Uuid::now_v7()],
            tenant_ids: vec![Uuid::now_v7()],
            guarantor_ids: vec![],
            starts_on,
            ends_on: None,
            rent_cents: 250_000,
            condominium_fee_cents: None,
            property_tax_cents: None,
            due_day: 10,
            guarantee: None,
            guarantee_ends_on: None,
            adjustment_index: None,
            next_adjustment_on: None,
            management: Some(Management {
                rent_receiver: RentReceiver::Broker,
                fee: Some(ten_percent(RentalFeeBase::Rent)),
                transfer_day: Some(15),
            }),
            brokerage_cents: None,
        },
        term_started_on: starts_on,
        adjustments: vec![],
        ending: None,
        is_renewal_dismissed: false,
        is_last: true,
        is_of_the_owners: true,
        anonymized_parties: 0,
        registered_by_member_id: Uuid::now_v7(),
        version: 1,
        created_at: clock::now(),
    };
    change(&mut record);
    Rental::restore(record)
}

fn ten_percent(base: RentalFeeBase) -> RentalFee {
    RentalFee::Percentage(Decimal::TEN, base)
}

fn with_the_fee(record: &mut RentalRecord, fee: RentalFee) {
    record.terms.management.as_mut().unwrap().fee = Some(fee);
}

fn adjustment(starts_on: Date, [old_rent_cents, new_rent_cents]: [i64; 2]) -> Adjustment {
    Adjustment {
        id: Uuid::now_v7(),
        old_rent_cents,
        new_rent_cents,
        percentage: None,
        starts_on,
        previous_adjustment_on: None,
    }
}

fn ended(ended_on: Date) -> Option<Ending> {
    Some(Ending {
        ended_on,
        reason: None,
        penalty: None,
    })
}

fn month(value: &str) -> RentalMonth {
    RentalMonth::parse(value).unwrap()
}

fn control(first_month: &str) -> MonthControl {
    MonthControl {
        first_month: month(first_month),
        charged_month: ChargedMonth::Previous,
        condominium_fee: None,
        property_tax: None,
    }
}

fn amounts(rental: &Rental, value: &str) -> MonthAmounts {
    MonthAmounts::by_contract(rental, &control("2027-01"), month(value))
}

/// The rent and the fee.
fn worth(rental: &Rental, value: &str) -> [i64; 2] {
    let amounts = amounts(rental, value);
    [amounts.rent_cents, amounts.fee_cents]
}

fn account([rent_cents, fee_cents]: [i64; 2], receipts: &[(Date, i64, i64)]) -> MonthAccount {
    let receipt = |&(received_on, amount_cents, late_charges_cents): &(Date, i64, i64)| Receipt {
        received_on,
        amount_cents,
        late_charges_cents,
    };
    MonthAccount {
        amounts: MonthAmounts {
            rent_cents,
            condominium_fee_cents: None,
            property_tax_cents: None,
            fee_cents,
        },
        rent_receiver: RentReceiver::Broker,
        is_dismissed: false,
        records: MonthRecords {
            receipts: receipts.iter().map(receipt).collect(),
            ..MonthRecords::default()
        },
    }
}

const ENTRY: Date = date!(2027 - 01 - 16);
const DUE: Date = date!(2027 - 02 - 10);
const TRANSFER: Date = date!(2027 - 02 - 15);
const WHOLE: [i64; 2] = [250_000, 25_000];

#[test]
fn a_month_is_read_only_as_it_is_written() {
    assert_eq!(month("2027-01").to_string(), "2027-01");
    assert_eq!(month("2027-02"), RentalMonth::of(date!(2027 - 02 - 28)));
    for value in [
        "",
        "2027",
        "2027-1",
        "2027-13",
        "2027-00",
        "2027-01-05",
        "+2027-01",
        "27-01",
    ] {
        assert_eq!(RentalMonth::parse(value), None, "{value}");
    }
}

#[test]
fn the_rent_of_a_month_is_the_one_of_its_days() {
    let entry = rental(ENTRY, |_| ());
    assert_eq!(worth(&entry, "2027-01"), [129_032, 12_903]);
    assert_eq!(worth(&entry, "2027-02"), WHOLE);
    assert_eq!(worth(&entry, "2026-12"), [0, 0]);

    let leaving = rental(ENTRY, |record| record.ending = ended(date!(2027 - 02 - 12)));
    assert_eq!(worth(&leaving, "2027-02"), [107_143, 10_714]);
    assert_eq!(worth(&leaving, "2027-03"), [0, 0]);

    let one_month = rental(date!(2027 - 01 - 10), |record| {
        record.ending = ended(date!(2027 - 01 - 10));
    });
    assert_eq!(worth(&one_month, "2027-01"), [8_065, 807]);
}

#[test]
fn a_whole_month_is_always_the_whole_rent() {
    let rental = rental(date!(2027 - 01 - 01), |record| {
        record.terms.rent_cents = 123_457;
    });
    // 29 February of 2028 is among them.
    let from_the_first = iter::successors(Some(month("2027-01")), |one| Some(one.following()));
    for month in from_the_first.take(24) {
        let amounts = MonthAmounts::by_contract(&rental, &control("2027-01"), month);
        assert_eq!(amounts.rent_cents, 123_457, "{month}");
    }
    assert_eq!(month("2028-02").length(), 29);
}

#[test]
fn each_adjustment_counts_from_its_day_on() {
    let adjusted = rental(ENTRY, |record| {
        record.adjustments = vec![adjustment(date!(2028 - 01 - 16), [250_000, 262_050])];
    });
    assert_eq!(worth(&adjusted, "2028-01")[0], 256_219);
    assert_eq!(worth(&adjusted, "2028-02"), [262_050, 26_205]);
    let part = |days, rent_cents| MonthPart { days, rent_cents };
    assert_eq!(
        month_parts(&adjusted, month("2028-01")),
        [part(15, 250_000), part(16, 262_050)]
    );

    let twice = rental(ENTRY, |record| {
        record.adjustments = vec![
            adjustment(date!(2028 - 04 - 11), [250_000, 280_000]),
            adjustment(date!(2028 - 04 - 21), [280_000, 310_000]),
        ];
    });
    assert_eq!(worth(&twice, "2028-04")[0], 280_000);
}

#[test]
fn a_fixed_fee_stops_at_the_rent_of_the_month() {
    let rental = rental(date!(2027 - 01 - 31), |record| {
        with_the_fee(record, RentalFee::Amount(25_000));
    });
    assert_eq!(worth(&rental, "2027-01"), [8_065, 8_065]);
    assert_eq!(worth(&rental, "2027-02"), WHOLE);
}

#[test]
fn the_charges_enter_the_month_and_the_base_of_the_fee_apart() {
    let charged = |payer, base| {
        let rental = rental(ENTRY, |record| {
            record.terms.condominium_fee_cents = Some(48_000);
            with_the_fee(record, ten_percent(base));
        });
        let control = MonthControl {
            condominium_fee: Some(payer),
            ..control("2027-01")
        };
        ["2027-01", "2027-02"].map(|value| {
            let amounts = MonthAmounts::by_contract(&rental, &control, month(value));
            [amounts.total_cents(), amounts.fee_cents]
        })
    };
    let over_all = RentalFeeBase::RentAndCharges;
    assert_eq!(
        charged(ChargePayer::WithRent, RentalFeeBase::Rent),
        [[153_806, 12_903], [298_000, 25_000]]
    );
    assert_eq!(
        charged(ChargePayer::WithRent, over_all),
        [[153_806, 15_381], [298_000, 29_800]]
    );
    assert_eq!(
        charged(ChargePayer::Tenant, over_all),
        [[129_032, 15_381], [250_000, 29_800]]
    );
}

#[test]
fn the_fee_to_propose_follows_the_amounts_of_the_month() {
    let rental = rental(ENTRY, |record| {
        record.terms.condominium_fee_cents = Some(48_000);
        with_the_fee(record, ten_percent(RentalFeeBase::RentAndCharges));
    });
    let changed = MonthAmounts {
        rent_cents: 240_000,
        ..amounts(&rental, "2027-02")
    };
    assert_eq!(changed.fee_by_contract(&rental, month("2027-02")), 28_800);
    let with_another_charge = MonthAmounts {
        condominium_fee_cents: Some(60_000),
        ..changed
    };
    assert_eq!(
        with_another_charge.fee_by_contract(&rental, month("2027-02")),
        30_000
    );
}

#[test]
fn a_charge_that_the_broker_paid_leaves_the_transfer() {
    let mut account = account([250_000, 25_000], &[(DUE, 298_000, 0)]);
    account.amounts.condominium_fee_cents = Some(48_000);
    assert_eq!(account.balance().to_transfer_cents, 273_000);
    account.records.deducted_cents = 48_000;
    assert_eq!(account.balance().to_transfer_cents, 225_000);
    account.amounts.fee_cents = 29_800;
    assert_eq!(account.balance().to_transfer_cents, 220_200);
}

#[test]
fn the_months_go_from_the_first_one_to_the_next_or_to_the_ending() {
    let today = date!(2027 - 03 - 20);
    let shown = |rental: &Rental, first: &str, stored: &[&str]| -> Vec<String> {
        let stored: Vec<_> = stored.iter().map(|value| month(value)).collect();
        let months = rental_months(rental, &control(first), &stored, today);
        months.iter().map(ToString::to_string).collect()
    };
    let running = rental(ENTRY, |_| ());
    assert_eq!(shown(&running, "2027-03", &[]), ["2027-03", "2027-04"]);
    // Never before the start, and each stored one once.
    assert_eq!(
        shown(&running, "2026-10", &["2027-02"]),
        ["2027-01", "2027-02", "2027-03", "2027-04"]
    );
    assert_eq!(shown(&running, "2027-05", &[]), Vec::<String>::new());

    let past_its_end = rental(ENTRY, |record| {
        record.terms.ends_on = Some(date!(2027 - 02 - 01));
    });
    assert_eq!(shown(&past_its_end, "2027-03", &[]).len(), 2);

    let ended = rental(ENTRY, |record| record.ending = ended(date!(2027 - 02 - 12)));
    assert_eq!(shown(&ended, "2027-01", &[]), ["2027-01", "2027-02"]);
    assert_eq!(shown(&ended, "2027-03", &[]), Vec::<String>::new());
    assert_eq!(
        shown(&ended, "2027-02", &["2027-03"]),
        ["2027-02", "2027-03"]
    );

    let not_managed = rental(ENTRY, |record| record.terms.management = None);
    let vacation = rental(ENTRY, |record| record.terms.kind = RentalKind::Vacation);
    for rental in [not_managed, vacation] {
        assert_eq!(shown(&rental, "2027-01", &["2027-02"]), ["2027-02"]);
    }
}

#[test]
fn the_due_date_follows_the_month_that_it_charges() {
    let due = |starts_on, due_day, charged, value| {
        let rental = rental(starts_on, |record| record.terms.due_day = due_day);
        due_on(&rental.record().terms, charged, month(value))
    };
    let (previous, current) = (ChargedMonth::Previous, ChargedMonth::Current);
    assert_eq!(due(ENTRY, 10, previous, "2027-01"), DUE);
    assert_eq!(due(ENTRY, 10, previous, "2027-02"), date!(2027 - 03 - 10));
    assert_eq!(due(ENTRY, 10, previous, "2027-12"), date!(2028 - 01 - 10));
    assert_eq!(due(ENTRY, 10, current, "2027-01"), ENTRY);
    assert_eq!(due(ENTRY, 10, current, "2027-02"), DUE);
    assert_eq!(due(ENTRY, 31, previous, "2027-01"), date!(2027 - 02 - 28));
    assert_eq!(due(ENTRY, 31, previous, "2028-01"), date!(2028 - 02 - 29));
    assert_eq!(due(ENTRY, 31, previous, "2027-03"), date!(2027 - 04 - 30));
}

#[test]
fn a_due_date_on_a_weekend_waits_for_the_monday_and_then_counts_its_days() {
    for (due_on, last_day, days) in [
        // A Wednesday, a Saturday, a Sunday, and the entry of the table, a Saturday.
        (DUE, DUE, 1),
        (date!(2027 - 04 - 10), date!(2027 - 04 - 12), 3),
        (date!(2027 - 02 - 28), date!(2027 - 03 - 01), 2),
        (ENTRY, date!(2027 - 01 - 18), 3),
    ] {
        assert_eq!(days_late(due_on, last_day), 0, "{due_on}");
        assert_eq!(
            days_late(due_on, last_day + Duration::DAY),
            days,
            "{due_on}"
        );
    }
}

#[test]
fn each_receipt_has_a_day_of_transfer_and_the_oldest_comes_first() {
    assert_eq!(transfer_on(DUE, DUE, 15), TRANSFER);
    assert_eq!(transfer_on(DUE, date!(2027 - 01 - 20), 15), TRANSFER);
    assert_eq!(
        transfer_on(DUE, date!(2027 - 02 - 20), 15),
        date!(2027 - 02 - 20)
    );
    // The 15th of January is before the due date.
    assert_eq!(transfer_on(ENTRY, ENTRY, 15), TRANSFER);
    assert_eq!(transfer_on(DUE, DUE, 10), DUE);
    assert_eq!(transfer_on(DUE, DUE, 31), date!(2027 - 02 - 28));

    let late = date!(2027 - 02 - 22);
    // Out of order, as they may be recorded.
    let mut account = account(WHOLE, &[(late, 100_000, 0), (DUE, 150_000, 0)]);
    let next = |account: &MonthAccount| account.next_transfer_on(DUE, Some(15));
    assert_eq!(next(&account), Some(TRANSFER));
    account.records.transferred_cents = 134_999;
    assert_eq!(next(&account), Some(TRANSFER));
    account.records.transferred_cents = 100_000;
    account.records.deducted_cents = 35_000;
    assert_eq!(next(&account), Some(late));
    assert_eq!(account.next_transfer_on(DUE, None), None);
    account.records.transferred_cents = 190_000;
    assert_eq!(next(&account), None);
}

#[test]
fn the_fee_already_earned_follows_all_that_was_paid() {
    for (worth, first, second, earned, to_transfer) in [
        (
            WHOLE,
            150_000,
            100_000,
            [15_000, 25_000],
            [135_000, 225_000],
        ),
        (
            [129_032, 12_903],
            50_000,
            79_032,
            [5_000, 12_903],
            [45_000, 116_129],
        ),
        // 5.001 and 5.000, never 5.001 twice.
        (WHOLE, 50_005, 50_005, [5_001, 10_001], [45_004, 90_009]),
    ] {
        let receipts = [(DUE, first, 0), (DUE, second, 0)];
        for count in [1, 2] {
            let balance = account(worth, &receipts[..count]).balance();
            assert_eq!(balance.earned_fee_cents, earned[count - 1]);
            assert_eq!(balance.to_transfer_cents, to_transfer[count - 1]);
        }
    }
}

#[test]
fn late_charges_go_to_the_landlord_without_a_fee_and_never_pay_the_rent() {
    let together = account(WHOLE, &[(DUE, 250_000, 26_000)]);
    // The penalty may be paid after the rent.
    let alone = account(WHOLE, &[(DUE, 250_000, 0), (DUE, 0, 26_000)]);
    for account in [together, alone] {
        let balance = account.balance();
        assert_eq!(balance.earned_fee_cents, 25_000);
        assert_eq!(balance.to_transfer_cents, 251_000);
        assert_eq!(balance.excess_cents, 0);
    }
    let only_charges = account(WHOLE, &[(DUE, 0, 26_000)]).balance();
    assert_eq!(only_charges.missing_cents, 250_000);
    assert_eq!(only_charges.to_transfer_cents, 26_000);
}

#[test]
fn what_was_transferred_above_is_advanced_until_the_tenant_pays() {
    let mut early = account(WHOLE, &[]);
    early.records.transferred_cents = 225_000;
    assert_eq!(early.balance().advanced_cents, 225_000);
    assert_eq!(early.balance().to_transfer_cents, 0);
    early.records.receipts = account(WHOLE, &[(DUE, 250_000, 0)]).records.receipts;
    assert_eq!(early.balance().advanced_cents, 0);
    assert_eq!(early.balance().to_transfer_cents, 0);

    let mut above = account(WHOLE, &[(DUE, 150_000, 0)]);
    above.records.transferred_cents = 140_000;
    assert_eq!(above.balance().advanced_cents, 5_000);

    // To two landlords.
    let mut shared = account(WHOLE, &[(DUE, 250_000, 0)]);
    shared.records.transferred_cents = 100_000 + 50_000;
    assert_eq!(shared.balance().to_transfer_cents, 75_000);
}

#[test]
fn what_was_paid_above_the_month_earns_no_fee_and_is_not_of_the_landlord() {
    let mut account = account([107_143, 10_714], &[(DUE, 150_000, 0), (DUE, 100_000, 0)]);
    let balance = account.balance();
    assert_eq!(balance.excess_cents, 142_857);
    assert_eq!(balance.earned_fee_cents, 10_714);
    assert_eq!(balance.to_transfer_cents, 96_429);
    account.records.returned_cents = 100_000;
    assert_eq!(account.balance().excess_cents, 42_857);
    assert_eq!(account.balance().to_transfer_cents, 96_429);

    // The ending was undone, and the month is whole again.
    account.amounts.rent_cents = 250_000;
    account.amounts.fee_cents = 25_000;
    let balance = account.balance();
    assert_eq!(balance.missing_cents, 100_000);
    assert_eq!(balance.earned_fee_cents, 15_000);
    assert_eq!(balance.to_transfer_cents, 135_000);

    account.amounts.rent_cents = 0;
    account.amounts.fee_cents = 0;
    account.records.returned_cents = 0;
    let balance = account.balance();
    assert_eq!(balance.excess_cents, 250_000);
    assert_eq!(
        [balance.earned_fee_cents, balance.to_transfer_cents],
        [0, 0]
    );
}

#[test]
fn paid_directly_there_is_only_a_fee_to_receive() {
    let mut account = account(WHOLE, &[(DUE, 150_000, 0)]);
    account.rent_receiver = RentReceiver::Landlord;
    let balance = account.balance();
    assert_eq!(balance.fee_to_receive_cents, 15_000);
    assert_eq!([balance.to_transfer_cents, balance.advanced_cents], [0, 0]);
    assert_eq!(account.next_transfer_on(DUE, Some(15)), None);
    account.records.administration_fee_cents = 10_000;
    assert_eq!(account.balance().fee_to_receive_cents, 5_000);
    // The month went down after the fee was paid.
    account.records.administration_fee_cents = 20_000;
    assert_eq!(account.balance().fee_to_receive_cents, 0);
}

#[test]
fn the_brokerage_goes_in_parts_until_its_total() {
    let whole = account(WHOLE, &[(DUE, 250_000, 0)]);
    let in_february = whole.balance().to_transfer_cents;
    assert_eq!(brokerage_left(250_000, 0, in_february), [250_000, 225_000]);
    let mut march = whole;
    assert_eq!(brokerage_left(250_000, 225_000, 225_000), [25_000, 25_000]);
    march.records.deducted_cents = 25_000;
    assert_eq!(march.balance().to_transfer_cents, 200_000);
    // The total of the contract may go down after it was paid.
    assert_eq!(brokerage_left(200_000, 250_000, 225_000), [0, 0]);
}

#[test]
fn the_situation_of_a_month_is_never_solved_by_a_part() {
    use MonthSituation::{Dismissed, Due, Late, Paid};
    let (on_the_day, after) = (DUE, DUE + Duration::DAY);
    let mut dismissed = account(WHOLE, &[]);
    dismissed.is_dismissed = true;
    let mut returned = account(WHOLE, &[(DUE, 250_000, 0)]);
    returned.records.returned_cents = 1;
    for (account, expected) in [
        (account(WHOLE, &[]), [Due, Late]),
        (account(WHOLE, &[(DUE, 249_999, 0)]), [Due, Late]),
        (account(WHOLE, &[(DUE, 0, 250_000)]), [Due, Late]),
        (account(WHOLE, &[(DUE, 250_000, 0)]), [Paid, Paid]),
        (returned, [Due, Late]),
        (dismissed.clone(), [Dismissed, Dismissed]),
        // Worth nothing by the contract.
        (account([0, 0], &[(DUE, 250_000, 0)]), [Paid, Paid]),
        (account([0, 0], &[]), [Due, Due]),
    ] {
        let found = [on_the_day, after].map(|today| account.situation(DUE, today));
        assert_eq!(found, expected, "{account:?}");
    }
    assert_eq!(dismissed.balance().missing_cents, 0);
}

/// 2.000 months drawn by a fixed sequence, so that a failure repeats.
#[test]
fn no_cent_is_lost_nor_created() {
    let mut state = 20_270_116_u64;
    let mut draw = |below: i64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        i64::try_from(state >> 33).unwrap() % below
    };
    for _ in 0..2_000 {
        let rent = 1 + draw(1_000_000);
        let worth = [rent, draw(rent + 1)];
        let receipts: Vec<_> = (0..1 + draw(4))
            .map(|_| {
                let received_on = DUE + Duration::days(draw(30));
                (received_on, draw(rent), draw(50_000))
            })
            .collect();
        let mut account = account(worth, &receipts);
        let received: i64 = receipts.iter().map(|(_, amount, _)| amount).sum();
        let late_charges: i64 = receipts.iter().map(|(_, _, charges)| charges).sum();
        account.records.returned_cents = draw((received - rent).max(0) + 1);
        account.records.deducted_cents = draw(rent);
        account.records.transferred_cents = draw(rent);
        let (balance, records) = (account.balance(), &account.records);

        let paid = received - records.returned_cents;
        assert_eq!(paid, rent - balance.missing_cents + balance.excess_cents);
        let kept = balance.to_transfer_cents - balance.advanced_cents + balance.earned_fee_cents;
        let gone = records.deducted_cents + records.transferred_cents;
        assert_eq!(kept + gone, paid.min(rent) + late_charges, "{account:?}");
        assert!((0..=worth[1]).contains(&balance.earned_fee_cents));
        if paid >= rent {
            assert_eq!(balance.earned_fee_cents, worth[1]);
        }
        // What is to transfer always has a day, and it is the one of a receipt.
        let day = account.next_transfer_on(DUE, Some(15));
        assert_eq!(day.is_some(), balance.to_transfer_cents > 0, "{account:?}");
    }
}

fn ledger(control: MonthControl, stored: Vec<MonthSheet>) -> MonthLedger {
    MonthLedger {
        control,
        stored,
        brokerage_paid_cents: 0,
        has_records: false,
    }
}

fn stored(rental: &Rental, control: &MonthControl, value: &str) -> MonthSheet {
    MonthSheet {
        version: 1,
        ..MonthSheet::not_stored(rental, control, month(value)).unwrap()
    }
}

#[test]
fn the_first_month_goes_from_the_start_to_the_oldest_one_stored() {
    let today = date!(2027 - 06 - 20);
    let one = rental(ENTRY, |_| {});
    let bounds = |rental: &Rental, ledger: Option<&MonthLedger>| {
        first_month_bounds(rental, ledger, today).map(|month| month.to_string())
    };
    assert_eq!(bounds(&one, None), ["2027-01", "2027-07"]);
    let chosen = control("2027-03");
    let with_history = ledger(chosen, vec![stored(&one, &chosen, "2027-04")]);
    assert_eq!(bounds(&one, Some(&with_history)), ["2027-01", "2027-04"]);

    let over = rental(ENTRY, |record| record.ending = ended(date!(2027 - 05 - 31)));
    assert_eq!(bounds(&over, None), ["2027-01", "2027-05"]);
    let later = rental(date!(2027 - 11 - 01), |_| {});
    assert_eq!(bounds(&later, None), ["2027-11", "2027-11"]);

    // Ten years, and one already chosen before them stays valid.
    let old = rental(date!(1950 - 01 - 01), |_| {});
    assert_eq!(bounds(&old, None), ["2017-06", "2027-07"]);
    let long_ago = ledger(control("2016-02"), vec![]);
    assert_eq!(bounds(&old, Some(&long_ago)), ["2016-02", "2027-07"]);
}

#[test]
fn a_control_is_refused_for_each_reason_of_its_own() {
    let today = date!(2027 - 06 - 20);
    let one = rental(ENTRY, |record| {
        record.terms.condominium_fee_cents = Some(48_000);
    });
    let good = MonthControl {
        condominium_fee: Some(ChargePayer::Tenant),
        property_tax: None,
        ..control("2027-01")
    };
    let field = |rental: &Rental, after: MonthControl| {
        let refused = check_control(rental, None, &after, today).unwrap_err();
        refused.body().error.field
    };
    assert_eq!(check_control(&one, None, &good, today).unwrap(), None);
    for value in ["2026-12", "2027-08"] {
        let after = MonthControl {
            first_month: month(value),
            ..good
        };
        assert_eq!(
            field(&one, after).as_deref(),
            Some("first_month"),
            "{value}"
        );
    }
    let nobody_pays = MonthControl {
        condominium_fee: None,
        ..good
    };
    assert_eq!(field(&one, nobody_pays).as_deref(), Some("condominium_fee"));
    let without_the_amount = MonthControl {
        property_tax: Some(ChargePayer::WithRent),
        ..good
    };
    assert_eq!(
        field(&one, without_the_amount).as_deref(),
        Some("property_tax")
    );
    for change in [
        |record: &mut RentalRecord| record.terms.management = None,
        |record: &mut RentalRecord| record.terms.kind = RentalKind::Vacation,
    ] {
        assert_eq!(field(&rental(ENTRY, change), good), None);
    }

    let charged_month = match good.charged_month {
        ChargedMonth::Previous => ChargedMonth::Current,
        ChargedMonth::Current => ChargedMonth::Previous,
    };
    let moved = MonthControl {
        charged_month,
        ..good
    };
    let mut before = ledger(good, vec![]);
    assert_eq!(
        check_control(&one, Some(&before), &moved, today).unwrap(),
        None
    );
    before.has_records = true;
    let refused = check_control(&one, Some(&before), &moved, today).unwrap();
    assert_eq!(refused, Some(MonthRefusal::HasRecords));
    assert_eq!(
        check_control(&one, Some(&before), &good, today).unwrap(),
        None
    );
}

#[test]
fn only_a_contract_that_changed_after_the_record_says_another_amount() {
    let one = rental(ENTRY, |_| {});
    let control = control("2027-01");
    let agreed = MonthAmounts {
        rent_cents: 200_000,
        ..amounts(&one, "2027-02")
    };
    let mut sheet = stored(&one, &control, "2027-02");
    sheet.account.amounts = agreed;
    assert_eq!(sheet.by_contract(&one, &control), None);

    let adjusted = rental(ENTRY, |record| {
        record.adjustments = vec![adjustment(date!(2027 - 02 - 01), [250_000, 262_050])];
    });
    let now = sheet.by_contract(&adjusted, &control).unwrap();
    assert_eq!(now.rent_cents, 262_050);
    sheet.account.is_dismissed = true;
    assert_eq!(sheet.by_contract(&adjusted, &control), None);
}

#[test]
fn a_month_worth_nothing_exists_only_when_it_was_stored() {
    let one = rental(ENTRY, |_| {});
    let control = control("2027-01");
    let kept = stored(&one, &control, "2027-03");
    let over = rental(ENTRY, |record| record.ending = ended(date!(2027 - 02 - 10)));
    let months = |ledger: &MonthLedger| -> Vec<String> {
        let sheets = ledger.sheets(&over, date!(2027 - 06 - 20));
        sheets.iter().map(|sheet| sheet.month.to_string()).collect()
    };
    assert_eq!(months(&ledger(control, vec![])), ["2027-01", "2027-02"]);
    assert_eq!(
        months(&ledger(control, vec![kept])),
        ["2027-01", "2027-02", "2027-03"]
    );
}
