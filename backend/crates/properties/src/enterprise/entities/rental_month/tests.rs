use std::collections::BTreeMap;

use rust_decimal::Decimal;
use shared_kernel::clock;
use time::macros::date;
use uuid::Uuid;

use super::*;
use crate::enterprise::entities::property::MAX_CENTS;
use crate::enterprise::entities::{Adjustment, Ending, Management, RentalRecord};
use crate::enterprise::value_objects::{DeductionReason, MonthFeeKind, RentalKind};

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
            landlord_shares: None,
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
        shares_set_at: None,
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
        earlier: vec![],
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
        id: Uuid::nil(),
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

/// What each of three landlords gets proposed, after the transfers to them and to somebody who left.
fn proposed(shares: [&str; 3], transferred: [i64; 4], deducted_cents: i64) -> [i64; 3] {
    let ids = [1, 2, 3].map(Uuid::from_u128);
    let shares: BTreeMap<_, _> = ids
        .into_iter()
        .zip(shares.map(|share| Decimal::from_str_exact(share).unwrap()))
        .collect();
    let mut account = account([129_032, 12_903], &[(DUE, 129_032, 0)]);
    let to = [ids[0], ids[1], ids[2], Uuid::from_u128(4)];
    account.records.transfers = to
        .into_iter()
        .zip(transferred)
        .filter(|(_, cents)| *cents > 0)
        .collect();
    account.records.transferred_cents = transferred.iter().sum();
    account.records.deducted_cents = deducted_cents;
    let proposed = account.proposed(&shares);
    let sum: i64 = proposed.values().sum();
    assert_eq!(sum, account.balance().to_transfer_cents);
    ids.map(|id| proposed[&id])
}

#[test]
fn the_proposal_of_each_landlord_follows_the_percentages_and_adds_up() {
    let thirds = ["33.3334", "33.3333", "33.3333"];
    for (shares, transferred, expected) in [
        (thirds, [0; 4], [38_710, 38_710, 38_709]),
        (["50", "50", "0"], [0; 4], [58_065, 58_064, 0]),
        // Done one by one, the last cent is still of the same one.
        (thirds, [38_710, 0, 0, 0], [0, 38_710, 38_709]),
        (thirds, [38_710, 38_710, 0, 0], [0, 0, 38_709]),
        (thirds, [10_000, 0, 0, 0], [28_710, 38_710, 38_709]),
        // More than the part of the first: what is left is of the other two, by their percentages.
        (["50", "25", "25"], [80_000, 0, 0, 0], [0, 18_065, 18_064]),
        // Who left received a part of the month.
        (["50", "50", "0"], [0, 0, 0, 16_129], [50_000, 50_000, 0]),
        // All of it, and more than there is.
        (thirds, [38_710, 38_710, 38_709, 0], [0; 3]),
        (thirds, [200_000, 0, 0, 0], [0; 3]),
    ] {
        assert_eq!(
            proposed(shares, transferred, 0),
            expected,
            "{transferred:?}"
        );
    }
    // A discount recorded after the first one received the whole of their part.
    let transferred = [38_710, 0, 0, 0];
    assert_eq!(proposed(thirds, transferred, 30_000), [0, 23_710, 23_709]);
}

/// `proposed` itself checks that they add up.
#[test]
fn paying_a_proposal_as_it_is_changes_no_other() {
    let shares = [
        ["33.3334", "33.3333", "33.3333"],
        ["50", "25", "25"],
        ["25", "25", "50"],
        ["10", "20.5", "69.5"],
        ["60", "40", "0"],
        ["0", "0.0001", "99.9999"],
        ["100", "0", "0"],
    ];
    let transferred = [
        [0; 4],
        // One above their part, then two, a part paid, and who left.
        [38_710, 0, 0, 0],
        [80_000, 0, 0, 0],
        [0, 0, 80_001, 0],
        [50_000, 40_000, 0, 0],
        [0, 45_001, 45_002, 0],
        [10_001, 7, 0, 0],
        [0, 1, 0, 16_129],
        [30_000, 0, 1, 33_333],
    ];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for shares in shares {
        for start in transferred {
            for deducted in [0, 1, 2, 12_345, 26_128, 30_000] {
                for order in orders {
                    let mut paid = start;
                    let mut wanted = proposed(shares, paid, deducted);
                    for one in order {
                        assert!(wanted[one] >= 0, "{shares:?} {start:?} {deducted}");
                        paid[one] += wanted[one];
                        wanted[one] = 0;
                        let now = proposed(shares, paid, deducted);
                        assert_eq!(now, wanted, "{shares:?} {start:?} {deducted} {order:?}");
                    }
                }
            }
        }
    }
}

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
        month_parts(&adjusted, &control("2027-01"), month("2028-01")),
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

fn earlier(item: RentalItem, from: &str, cents: Option<i64>) -> EarlierAmount {
    EarlierAmount {
        item,
        from: month(from),
        before: Agreed {
            amount_cents: cents,
            ..Agreed::default()
        },
    }
}

fn paid_by(item: RentalItem, from: &str, payer: Option<ChargePayer>) -> EarlierAmount {
    EarlierAmount {
        before: Agreed {
            payer,
            ..Agreed::default()
        },
        ..earlier(item, from, None)
    }
}

#[test]
fn a_change_is_undone_in_the_months_before_the_one_it_counts_from() {
    let rental = rental(ENTRY, |record| {
        record.terms.condominium_fee_cents = Some(48_000);
        with_the_fee(record, ten_percent(RentalFeeBase::RentAndCharges));
    });
    let worth = |payer, earlier| {
        let control = MonthControl {
            condominium_fee: Some(payer),
            earlier,
            ..control("2027-01")
        };
        ["2027-02", "2027-03", "2027-04"].map(|value| {
            let amounts = MonthAmounts::by_contract(&rental, &control, month(value));
            [amounts.total_cents(), amounts.fee_cents]
        })
    };
    let (with_rent, tenant) = (ChargePayer::WithRent, ChargePayer::Tenant);
    let (nothing, direct, all) = ([250_000, 25_000], [250_000, 29_800], [298_000, 29_800]);
    let condominium = |from, cents| earlier(RentalItem::CondominiumFee, from, cents);
    let absent = |from| condominium(from, None);
    assert_eq!(
        worth(with_rent, vec![absent("2027-03")]),
        [nothing, all, all]
    );
    assert_eq!(
        worth(tenant, vec![absent("2027-03")]),
        [nothing, direct, direct]
    );
    // It was already in the base of the fee.
    let unchosen = paid_by(RentalItem::CondominiumFeePayer, "2027-03", None);
    assert_eq!(worth(with_rent, vec![unchosen]), [direct, all, all]);

    let paid = |from| condominium(from, Some(20_000));
    let less = [270_000, 27_000];
    for (changes, expected) in [
        (
            vec![absent("2027-03"), paid("2027-04")],
            [nothing, less, all],
        ),
        // Two in the same month: before it, what there was before the first.
        (
            vec![absent("2027-03"), paid("2027-03")],
            [nothing, all, all],
        ),
        // The last one counts from an older month, and takes the place of the other from there on.
        (
            vec![absent("2027-04"), paid("2027-03")],
            [nothing, all, all],
        ),
    ] {
        assert_eq!(worth(with_rent, changes), expected);
    }
}

#[test]
fn an_adjustment_wins_over_the_rent_before_a_correction() {
    let adjusted = rental(ENTRY, |record| {
        record.adjustments = vec![adjustment(date!(2027 - 04 - 01), [250_000, 280_000])];
    });
    let control = MonthControl {
        earlier: vec![earlier(RentalItem::Rent, "2027-06", Some(200_000))],
        ..control("2027-01")
    };
    let rent = ["2027-01", "2027-03", "2027-04", "2027-06"]
        .map(|value| MonthAmounts::by_contract(&adjusted, &control, month(value)).rent_cents);
    // January has 16 of its 31 days.
    assert_eq!(rent, [103_226, 200_000, 280_000, 280_000]);
}

#[test]
fn each_change_keeps_what_was_before_from_the_chosen_month_on() {
    let before = rental(ENTRY, |record| {
        record.terms.condominium_fee_cents = Some(48_000);
    });
    let changed = rental(ENTRY, |record| {
        record.terms.rent_cents = 260_000;
        record.terms.property_tax_cents = Some(10_000);
    });
    let (with_rent, tenant) = (Some(ChargePayer::WithRent), Some(ChargePayer::Tenant));
    let today = date!(2027 - 05 - 20);
    let old = earlier(RentalItem::CondominiumFee, "2027-03", None);
    let mut book = ledger(
        MonthControl {
            condominium_fee: with_rent,
            earlier: vec![old],
            ..control("2027-01")
        },
        vec![],
    );
    let correct = |book: &MonthLedger, after, payers, from| {
        MonthControl::corrected(Some(book), [&before, after], payers, from, today)
    };
    let kept = |from| {
        vec![
            old,
            earlier(RentalItem::Rent, from, Some(250_000)),
            earlier(RentalItem::CondominiumFee, from, Some(48_000)),
            paid_by(RentalItem::CondominiumFeePayer, from, with_rent),
            earlier(RentalItem::PropertyTax, from, None),
            // The one who pays what enters.
            paid_by(RentalItem::PropertyTaxPayer, from, tenant),
        ]
    };
    for (chosen, from) in [
        (None, "2027-05"),
        (Some("2027-02"), "2027-02"),
        (Some("2027-06"), "2027-06"),
    ] {
        let corrected = correct(&book, &changed, [None, tenant], chosen.map(month));
        assert_eq!(corrected.unwrap().unwrap().earlier, kept(from));
    }
    assert_eq!(correct(&book, &before, [None, None], None).unwrap(), None);

    let adjusted = |payer, from| {
        let control = MonthControl {
            condominium_fee: payer,
            ..control("2027-01")
        };
        control.adjusted(Some(&book), &before, from, today)
    };
    let direct = adjusted(tenant, Some(month("2027-04"))).unwrap();
    let was = paid_by(RentalItem::CondominiumFeePayer, "2027-04", with_rent);
    assert_eq!(direct.earlier, [old, was]);
    assert_eq!(adjusted(with_rent, None).unwrap().earlier, [old]);

    // Never a past month that is stored, nor one that the rental does not have.
    let sheet = |value: usize| MonthSheet {
        version: 1,
        ..book.sheets(&before, today)[value].clone()
    };
    let stored = [1, 4].map(sheet).to_vec();
    book.stored = stored;
    let months = book
        .control
        .months_to_change_from(&before, &book.stored, today);
    let shown: Vec<_> = months.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        ["2027-01", "2027-03", "2027-04", "2027-05", "2027-06"]
    );
    for refused in ["2026-12", "2027-02", "2027-07"] {
        let refused = correct(&book, &changed, [None, tenant], Some(month(refused)));
        let field = refused.unwrap_err().body().error.field;
        assert_eq!(field.as_deref(), Some("amounts_from"));
    }
    let stopped = rental(ENTRY, |record| record.terms.management = None);
    assert_eq!(book.control.months_to_change_from(&stopped, &[], today), []);
}

#[test]
fn the_fee_changes_from_the_same_month_on() {
    let over_all = ten_percent(RentalFeeBase::RentAndCharges);
    let before = rental(ENTRY, |record| {
        record.terms.condominium_fee_cents = Some(48_000);
        with_the_fee(record, over_all);
    });
    let after = rental(ENTRY, |record| {
        with_the_fee(record, RentalFee::Amount(20_000))
    });
    let book = ledger(
        MonthControl {
            condominium_fee: Some(ChargePayer::WithRent),
            ..control("2027-01")
        },
        vec![],
    );
    let today = date!(2027 - 04 - 20);
    let changed =
        MonthControl::corrected(Some(&book), [&before, &after], [None, None], None, today);
    let changed = changed.unwrap().unwrap();
    let worth = |rental: &Rental, control: &MonthControl, value: &str| {
        let amounts = MonthAmounts::by_contract(rental, control, month(value));
        [amounts.total_cents(), amounts.fee_cents]
    };
    let old = [298_000, 29_800];
    assert_eq!(worth(&after, &changed, "2027-03"), old);
    assert_eq!(worth(&after, &changed, "2027-04"), [250_000, 20_000]);

    let back = MonthLedger {
        control: changed,
        ..book
    };
    let payers = [Some(ChargePayer::WithRent), None];
    let back = MonthControl::corrected(Some(&back), [&after, &before], payers, None, today);
    let back = back.unwrap().unwrap();
    for value in ["2027-02", "2027-03", "2027-04"] {
        assert_eq!(worth(&before, &back, value), old);
    }
}

/// Each step changes one thing, from a month on: the charge with who pays it when it enters, or only who pays.
#[test]
fn each_term_keeps_its_own_history() {
    use ChargePayer::{Tenant, WithRent};
    enum Step {
        Contract(Option<i64>, Option<ChargePayer>, RentalFee),
        Payer(ChargePayer),
    }
    use Step::{Contract, Payer};
    let (over_rent, over_all) = (
        ten_percent(RentalFeeBase::Rent),
        ten_percent(RentalFeeBase::RentAndCharges),
    );
    let five = RentalFee::Percentage(Decimal::from(5), RentalFeeBase::Rent);
    let amount = |cents| Contract(Some(cents), None, over_rent);
    let today = date!(2027 - 04 - 20);
    let (now, past, between) = ("2027-04", "2027-02", "2027-03");
    let old = Some(48_000);
    let (rent, charged) = ([250_000, 25_000], [298_000, 25_000]);
    for (name, start, steps, expected) in [
        (
            "another amount now, and who pays from the past",
            (old, Some(Tenant)),
            vec![(now, amount(60_000)), (past, Payer(WithRent))],
            [charged, charged, [310_000, 25_000]],
        ),
        (
            "who pays now, and another amount from the past",
            (old, Some(Tenant)),
            vec![(now, Payer(WithRent)), (past, amount(50_000))],
            [rent, rent, [300_000, 25_000]],
        ),
        (
            "a contract without the choice",
            (old, None),
            vec![(now, amount(60_000)), (past, Payer(WithRent))],
            [charged, charged, [310_000, 25_000]],
        ),
        (
            "a charge that entered now, taken back to the past",
            (None, None),
            vec![
                (now, Contract(old, Some(WithRent), over_rent)),
                (past, amount(50_000)),
            ],
            [[300_000, 25_000]; 3],
        ),
        (
            "a charge that left without the choice, and entered again with it",
            (old, None),
            vec![
                (between, Contract(None, None, over_rent)),
                (now, Contract(old, Some(WithRent), over_rent)),
            ],
            [rent, rent, charged],
        ),
        (
            "a charge that left, and entered again from an older month with another payer",
            (old, Some(WithRent)),
            vec![
                (now, Contract(None, None, over_rent)),
                (between, Contract(old, Some(Tenant), over_rent)),
            ],
            [charged, rent, rent],
        ),
        (
            "another percentage now, and another base from the past",
            (old, Some(WithRent)),
            vec![
                (now, Contract(old, None, five)),
                (
                    past,
                    Contract(
                        old,
                        None,
                        RentalFee::Percentage(Decimal::from(5), RentalFeeBase::RentAndCharges),
                    ),
                ),
            ],
            [[298_000, 29_800], [298_000, 29_800], [298_000, 14_900]],
        ),
        (
            "a fee that was an amount for a while",
            (old, Some(WithRent)),
            vec![
                (between, Contract(old, None, RentalFee::Amount(20_000))),
                (now, Contract(old, None, over_all)),
            ],
            [charged, [298_000, 20_000], [298_000, 29_800]],
        ),
    ] {
        let with = |cents, fee| {
            rental(ENTRY, |record| {
                record.terms.condominium_fee_cents = cents;
                with_the_fee(record, fee);
            })
        };
        let mut contract = with(start.0, over_rent);
        let mut book = ledger(
            MonthControl {
                condominium_fee: start.1,
                ..control("2027-01")
            },
            vec![],
        );
        for (from, step) in steps {
            let from = Some(month(from));
            match step {
                Contract(cents, payer, fee) => {
                    let after = with(cents, fee);
                    let changed = MonthControl::corrected(
                        Some(&book),
                        [&contract, &after],
                        [payer, None],
                        from,
                        today,
                    );
                    book.control = changed.unwrap().unwrap();
                    contract = after;
                }
                Payer(payer) => {
                    let control = MonthControl {
                        condominium_fee: Some(payer),
                        ..book.control.clone()
                    };
                    book.control = control
                        .adjusted(Some(&book), &contract, from, today)
                        .unwrap();
                }
            }
        }
        let worth = [past, between, now].map(|value| {
            let amounts = MonthAmounts::by_contract(&contract, &book.control, month(value));
            [amounts.total_cents(), amounts.fee_cents]
        });
        assert_eq!(worth, expected, "{name}");
    }
}

#[test]
fn only_the_months_without_a_record_move() {
    let [before, after] =
        [250_000, 300_000].map(|cents| rental(ENTRY, |record| record.terms.rent_cents = cents));
    let today = date!(2027 - 04 - 20);
    let mut book = ledger(control("2027-01"), vec![]);
    book.stored = vec![MonthSheet {
        version: 1,
        ..book.sheets(&before, today)[2].clone()
    }];
    let from = Some(month("2027-02"));
    let changed =
        MonthControl::corrected(Some(&book), [&before, &after], [None, None], from, today);
    let moves = book.moves([&before, &after], &changed.unwrap().unwrap(), today);
    let moves: Vec<_> = moves
        .iter()
        .map(|one| {
            let [old, new] = [one.before, one.after].map(|one| [one.total_cents(), one.fee_cents]);
            (one.month.to_string(), old, new)
        })
        .collect();
    let new = [300_000, 30_000];
    let moved = ["2027-02", "2027-04", "2027-05"].map(|month| (month.to_string(), WHOLE, new));
    assert_eq!(moves, moved);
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
    assert_eq!(
        changed.fee_by_contract(&rental, &control("2027-01"), month("2027-02")),
        28_800
    );
    let with_another_charge = MonthAmounts {
        condominium_fee_cents: Some(60_000),
        ..changed
    };
    assert_eq!(
        with_another_charge.fee_by_contract(&rental, &control("2027-01"), month("2027-02")),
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
    let with_history = ledger(chosen.clone(), vec![stored(&one, &chosen, "2027-04")]);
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
            ..good.clone()
        };
        assert_eq!(
            field(&one, after).as_deref(),
            Some("first_month"),
            "{value}"
        );
    }
    let nobody_pays = MonthControl {
        condominium_fee: None,
        ..good.clone()
    };
    assert_eq!(field(&one, nobody_pays).as_deref(), Some("condominium_fee"));
    let without_the_amount = MonthControl {
        property_tax: Some(ChargePayer::WithRent),
        ..good.clone()
    };
    assert_eq!(
        field(&one, without_the_amount).as_deref(),
        Some("property_tax")
    );
    for change in [
        |record: &mut RentalRecord| record.terms.management = None,
        |record: &mut RentalRecord| record.terms.kind = RentalKind::Vacation,
    ] {
        assert_eq!(field(&rental(ENTRY, change), good.clone()), None);
    }

    let charged_month = match good.charged_month {
        ChargedMonth::Previous => ChargedMonth::Current,
        ChargedMonth::Current => ChargedMonth::Previous,
    };
    let moved = MonthControl {
        charged_month,
        ..good.clone()
    };
    let mut before = ledger(good.clone(), vec![]);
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
    assert_eq!(
        months(&ledger(control.clone(), vec![])),
        ["2027-01", "2027-02"]
    );
    assert_eq!(
        months(&ledger(control.clone(), vec![kept])),
        ["2027-01", "2027-02", "2027-03"]
    );
}

const NEW_YEAR: Date = date!(2027 - 01 - 01);
const TODAY: Date = date!(2027 - 03 - 20);

/// 2,500 of rent and 250 of fee, with the receipts and what went back to the tenant.
fn january(
    receipts: &[(Date, i64, i64)],
    returned_cents: i64,
) -> (Rental, MonthLedger, MonthSheet) {
    let rental = rental(NEW_YEAR, |_| {});
    let control = control("2027-01");
    let mut sheet = stored(&rental, &control, "2027-01");
    sheet.account = account([250_000, 25_000], receipts);
    sheet.account.records.returned_cents = returned_cents;
    (rental, ledger(control.clone(), vec![]), sheet)
}

fn field(
    (rental, ledger, sheet): &(Rental, MonthLedger, MonthSheet),
    change: MonthChange,
) -> Option<String> {
    let mut after = sheet.clone();
    let refused = after.change(&change, (rental, ledger), TODAY).unwrap_err();
    assert_eq!(&after, sheet, "{change:?}");
    refused.body().error.field
}

fn receipt(received_on: Date, amount_cents: i64, late_charges_cents: i64) -> MonthChange {
    MonthChange::Receipt(Receipt {
        id: Uuid::nil(),
        received_on,
        amount_cents,
        late_charges_cents,
    })
}

#[test]
fn a_receipt_goes_up_to_what_is_missing_and_a_paid_month_takes_only_late_charges() {
    let tomorrow = TODAY + Duration::days(1);
    let open = january(&[(TODAY, 100_000, 0)], 0);
    for (change, expected) in [
        (receipt(tomorrow, 150_000, 0), "on"),
        (receipt(date!(1949 - 12 - 31), 150_000, 0), "on"),
        (receipt(TODAY, 150_001, 0), "amount_cents"),
        (receipt(TODAY, 0, 0), "amount_cents"),
        (receipt(TODAY, -1, 5), "amount_cents"),
        (receipt(TODAY, 1, -1), "late_charges_cents"),
    ] {
        assert_eq!(
            field(&open, change).as_deref(),
            Some(expected),
            "{change:?}"
        );
    }
    let paid = january(&[(TODAY, 250_000, 0)], 0);
    let nothing = field(&paid, receipt(TODAY, 0, 0));
    assert_eq!(nothing.as_deref(), Some("late_charges_cents"));
    for ((rental, ledger, mut sheet), change) in [
        (open, receipt(TODAY, 150_000, 6_000)),
        (paid, receipt(TODAY, 0, 6_000)),
    ] {
        let refused = sheet.change(&change, (&rental, &ledger), TODAY).unwrap();
        assert_eq!(refused, None, "{change:?}");
    }
}

#[test]
fn no_record_is_worth_more_than_the_database_holds() {
    let (rental, ledger, mut sheet) = january(&[], 0);
    sheet.account.amounts.rent_cents = MAX_CENTS;
    sheet.account.amounts.condominium_fee_cents = Some(MAX_CENTS);
    let mut over = sheet.clone();
    over.account.records.receipts = vec![
        Receipt {
            id: Uuid::nil(),
            received_on: TODAY,
            amount_cents: 2 * MAX_CENTS,
            late_charges_cents: 0,
        };
        2
    ];
    let back = |amount_cents| MonthChange::Return {
        returned_on: TODAY,
        amount_cents,
    };
    for (sheet, most, above) in [
        (
            sheet,
            receipt(TODAY, MAX_CENTS, 0),
            receipt(TODAY, MAX_CENTS + 1, 0),
        ),
        (over, back(MAX_CENTS), back(MAX_CENTS + 1)),
    ] {
        let mut state = (rental.clone(), ledger.clone(), sheet);
        let refused = field(&state, above);
        assert_eq!(refused.as_deref(), Some("amount_cents"), "{above:?}");
        let allowed = state.2.change(&most, (&rental, &ledger), TODAY).unwrap();
        assert_eq!(allowed, None, "{most:?}");
    }
}

#[test]
fn a_return_goes_up_to_the_excess_and_holds_the_receipt_that_made_it() {
    let back = |amount_cents| MonthChange::Return {
        returned_on: TODAY,
        amount_cents,
    };
    let over = january(&[(TODAY, 250_000, 0), (TODAY, 30_000, 0)], 0);
    for amount_cents in [0, 30_001] {
        let refused = field(&over, back(amount_cents));
        assert_eq!(refused.as_deref(), Some("amount_cents"), "{amount_cents}");
    }
    let (rental, ledger, mut sheet) = over;
    let mut allowed = |change| sheet.change(&change, (&rental, &ledger), TODAY).unwrap();
    assert_eq!(allowed(back(30_000)), None);

    // 300 above the month: 100 went back, so 200 of the receipts may still leave.
    let ids = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
    let receipts = [(TODAY, 260_000, 0), (TODAY, 20_000, 0), (TODAY, 0, 500)];
    let (rental, ledger, mut sheet) = january(&receipts, 10_000);
    for (one, id) in sheet.account.records.receipts.iter_mut().zip(ids) {
        one.id = id;
    }
    let mut remove = |id| {
        let removal = MonthChange::Removal(id);
        sheet.change(&removal, (&rental, &ledger), TODAY).unwrap()
    };
    assert_eq!(remove(ids[0]), Some(MonthRefusal::ReceiptReturned));
    assert_eq!(remove(ids[1]), None);
    assert_eq!(remove(ids[2]), None);
    // One of another kind.
    assert_eq!(remove(Uuid::now_v7()), None);
}

#[test]
fn a_transfer_goes_to_a_landlord_of_now_and_above_what_there_is_only_confirmed() {
    let paid = january(&[(TODAY, 250_000, 0)], 0);
    let landlord = paid.0.record().terms.landlord_ids[0];
    let transfer = |amount_cents, contact_id, confirms_advance| MonthChange::Transfer {
        transferred_on: TODAY,
        amount_cents,
        contact_id,
        confirms_advance,
    };
    for (change, expected) in [
        (transfer(225_001, landlord, false), "confirms_advance"),
        (transfer(1, Uuid::now_v7(), true), "contact_id"),
        (transfer(0, landlord, true), "amount_cents"),
    ] {
        assert_eq!(
            field(&paid, change).as_deref(),
            Some(expected),
            "{change:?}"
        );
    }
    let (rental, ledger, mut sheet) = paid.clone();
    for change in [
        transfer(225_000, landlord, false),
        transfer(225_001, landlord, true),
    ] {
        let refused = sheet.change(&change, (&rental, &ledger), TODAY).unwrap();
        assert_eq!(refused, None);
    }
    let mut direct = paid;
    direct.2.account.rent_receiver = RentReceiver::Landlord;
    let refused = field(&direct, transfer(1, landlord, true));
    assert_eq!(refused.as_deref(), Some("kind"));
}

#[test]
fn the_amounts_of_a_month_are_checked_and_only_choosing_them_silences_the_contract() {
    let (one, ledger, mut sheet) = january(&[(TODAY, 200_000, 0)], 0);
    let of = |rent_cents, fee_cents, confirms_excess| MonthChange::Amounts {
        amounts: MonthAmounts {
            rent_cents,
            fee_cents,
            ..sheet.account.amounts
        },
        confirms_excess,
    };
    let state = (one, ledger.clone(), sheet.clone());
    for (change, expected) in [
        (of(0, 0, true), "rent_cents"),
        (of(240_000, 240_001, true), "fee_cents"),
        (of(240_000, -1, true), "fee_cents"),
        (of(199_999, 0, false), "confirms_excess"),
    ] {
        assert_eq!(
            field(&state, change).as_deref(),
            Some(expected),
            "{change:?}"
        );
    }
    let with_condominium = MonthChange::Amounts {
        amounts: MonthAmounts {
            condominium_fee_cents: Some(1),
            ..sheet.account.amounts
        },
        confirms_excess: true,
    };
    let refused = field(&state, with_condominium);
    assert_eq!(refused.as_deref(), Some("condominium_fee_cents"));
    let (lower, agreed) = (of(199_999, 0, true), of(240_000, 24_000, false));

    // Adjusted after the month was stored.
    let adjusted = rental(NEW_YEAR, |record| {
        record.adjustments = vec![adjustment(NEW_YEAR, [250_000, 262_050])];
    });
    let by_contract = sheet.by_contract(&adjusted, &ledger.control).unwrap();
    let contract = (&adjusted, &ledger);
    let paid = receipt(TODAY, 1, 0);
    assert_eq!(sheet.change(&paid, contract, TODAY).unwrap(), None);
    assert_eq!(
        sheet.by_contract(&adjusted, &ledger.control),
        Some(by_contract)
    );
    let stale = MonthChange::ContractAmounts(sheet.account.amounts);
    let refused = sheet.change(&stale, contract, TODAY).unwrap();
    assert_eq!(refused, Some(MonthRefusal::MonthChanged));

    let mut used = sheet.clone();
    for (sheet, change, rent_cents) in [
        (
            &mut used,
            MonthChange::ContractAmounts(by_contract),
            262_050,
        ),
        (&mut sheet, agreed, 240_000),
    ] {
        assert_eq!(sheet.change(&change, contract, TODAY).unwrap(), None);
        assert_eq!(sheet.account.amounts.rent_cents, rent_cents);
        assert_eq!(sheet.by_contract(&adjusted, &ledger.control), None);
    }
    assert_eq!(sheet.change(&lower, contract, TODAY).unwrap(), None);
    assert_eq!(sheet.account.balance().excess_cents, 1);
}

#[test]
fn a_dismissed_month_takes_nothing_until_it_is_undone() {
    let (rental, ledger, mut sheet) = january(&[], 0);
    let contract = (&rental, &ledger);
    for add in [
        |records: &mut MonthRecords| records.deducted_cents = 1,
        |records: &mut MonthRecords| records.transferred_cents = 1,
        |records: &mut MonthRecords| records.administration_fee_cents = 1,
        |records: &mut MonthRecords| records.brokerage_fee_cents = 1,
    ] {
        let mut with_one = sheet.clone();
        add(&mut with_one.account.records);
        let refused = with_one.change(&MonthChange::Dismissal, contract, TODAY);
        assert_eq!(refused.unwrap(), Some(MonthRefusal::MonthHasRecords));
        assert!(
            !with_one
                .actions(&rental, &ledger)
                .contains(&MonthAction::Dismiss)
        );
    }
    let dismissal = MonthChange::Dismissal;
    assert!(!dismissal.is_done(Some(&sheet)));
    assert_eq!(sheet.change(&dismissal, contract, TODAY).unwrap(), None);
    assert!(dismissal.is_done(Some(&sheet)));
    assert_eq!(
        sheet.actions(&rental, &ledger),
        [MonthAction::UndoDismissal]
    );
    assert!(
        sheet
            .change(&receipt(TODAY, 1, 0), contract, TODAY)
            .is_err()
    );
    let undone = MonthChange::DismissalUndone;
    assert_eq!(sheet.change(&undone, contract, TODAY).unwrap(), None);
    assert_eq!(sheet.account.balance().missing_cents, 250_000);
}

#[test]
fn a_deduction_and_a_fee_follow_the_way_of_the_money_and_the_brokerage_its_total() {
    let brokerage = 100_000;
    let deduction = |amount_cents, reason, confirms_advance| MonthChange::Deduction {
        deducted_on: TODAY,
        amount_cents,
        reason,
        confirms_advance,
    };
    let fee = |amount_cents, kind| MonthChange::Fee {
        received_on: TODAY,
        amount_cents,
        kind,
    };
    let (repair, of_the_rental) = (DeductionReason::Repair, DeductionReason::Brokerage);
    let without_it = january(&[(TODAY, 250_000, 0)], 0);
    let refused = field(&without_it, deduction(1, of_the_rental, true));
    assert_eq!(refused.as_deref(), Some("reason"));

    let with_it = |receipts: &[(Date, i64, i64)], receiver| {
        let (_, mut ledger, mut sheet) = january(receipts, 0);
        ledger.brokerage_paid_cents = 40_000;
        sheet.account.rent_receiver = receiver;
        let rental = rental(NEW_YEAR, |record| {
            record.terms.brokerage_cents = Some(brokerage);
        });
        (rental, ledger, sheet)
    };
    // 500 received, of which 450 are of the landlord; 600 of the brokerage are missing.
    let ours = with_it(&[(TODAY, 50_000, 0)], RentReceiver::Broker);
    for (change, expected) in [
        (deduction(45_001, repair, false), "confirms_advance"),
        (deduction(45_001, of_the_rental, true), "amount_cents"),
        (deduction(0, repair, true), "amount_cents"),
        (fee(1, MonthFeeKind::Administration), "kind"),
    ] {
        assert_eq!(
            field(&ours, change).as_deref(),
            Some(expected),
            "{change:?}"
        );
    }
    let direct = with_it(&[(TODAY, 50_000, 0)], RentReceiver::Landlord);
    for (change, expected) in [
        (fee(5_001, MonthFeeKind::Administration), "amount_cents"),
        (fee(60_001, MonthFeeKind::Brokerage), "amount_cents"),
        (deduction(1, repair, true), "kind"),
    ] {
        assert_eq!(
            field(&direct, change).as_deref(),
            Some(expected),
            "{change:?}"
        );
    }
    for ((rental, ledger, mut sheet), changes) in [
        (
            ours,
            [
                deduction(45_001, repair, true),
                deduction(45_000, of_the_rental, false),
            ],
        ),
        (
            direct,
            [
                fee(5_000, MonthFeeKind::Administration),
                fee(60_000, MonthFeeKind::Brokerage),
            ],
        ),
    ] {
        for change in changes {
            let refused = sheet.change(&change, (&rental, &ledger), TODAY).unwrap();
            assert_eq!(refused, None, "{change:?}");
        }
        let actions = sheet.actions(&rental, &ledger);
        let is_ours = sheet.account.rent_receiver == RentReceiver::Broker;
        assert_eq!(actions.contains(&MonthAction::Deduction), is_ours);
        assert_eq!(actions.contains(&MonthAction::Transfer), is_ours);
        assert_eq!(actions.contains(&MonthAction::Fee), !is_ours);
    }
}

#[test]
fn the_day_of_the_transfer_follows_what_went_back_and_a_penalty_paid_later() {
    let (early, later) = (date!(2027 - 02 - 05), date!(2027 - 02 - 20));
    let mut one = account(
        [240_000, 24_000],
        &[(early, 200_000, 0), (later, 50_000, 0)],
    );
    one.records.returned_cents = 10_000;
    let day = |account: &MonthAccount| account.next_transfer_on(DUE, Some(15));
    assert_eq!(day(&one), Some(TRANSFER));
    // All of the first receipt, less its part of the fee.
    one.records.transferred_cents = 180_000;
    assert_eq!(day(&one), Some(later));
    one.records.transferred_cents = 216_000;
    assert_eq!(day(&one), None);
    // The whole second one went back.
    let mut one = account(
        [200_000, 20_000],
        &[(early, 200_000, 0), (later, 50_000, 0)],
    );
    one.records.returned_cents = 50_000;
    one.records.transferred_cents = 180_000;
    assert_eq!(day(&one), None);

    let penalty = date!(2027 - 03 - 03);
    let mut one = account(
        [250_000, 25_000],
        &[(early, 250_000, 0), (penalty, 0, 6_000)],
    );
    assert_eq!(day(&one), Some(TRANSFER));
    one.records.transferred_cents = 225_000;
    assert_eq!(day(&one), Some(penalty));
    one.records.transferred_cents = 231_000;
    assert_eq!(day(&one), None);
}

#[test]
fn the_sums_of_the_account_never_mix_the_money_of_two_landlords() {
    let (rental, _, paid) = january(&[(TODAY, 250_000, 0)], 0);
    let with = |change: &dyn Fn(&mut MonthSheet)| {
        let mut sheet = paid.clone();
        change(&mut sheet);
        sheet
    };
    // Due on 2027-02-10, as every one but the next.
    let advanced = with(&|sheet| sheet.account.records.transferred_cents = 235_000);
    let over = with(&|sheet| sheet.account.records.receipts[0].amount_cents = 260_000);
    let late = with(&|sheet| sheet.account.records.receipts[0].amount_cents = 100_000);
    let coming = with(&|sheet| {
        sheet.account.records = MonthRecords::default();
        sheet.due_on = date!(2027 - 04 - 10);
    });
    let direct = with(&|sheet| {
        sheet.account.rent_receiver = RentReceiver::Landlord;
        sheet.account.records.receipts[0].amount_cents = 260_000;
        sheet.account.records.administration_fee_cents = 10_000;
    });
    let direct_late = with(&|sheet| {
        sheet.account.rent_receiver = RentReceiver::Landlord;
        sheet.account.records = MonthRecords::default();
    });
    let dismissed = with(&|sheet| {
        sheet.account.records = MonthRecords::default();
        sheet.account.is_dismissed = true;
    });
    let february = RentalMonth::of(DUE);
    let sheets = [
        paid,
        advanced,
        over,
        late,
        coming,
        direct,
        direct_late,
        dismissed,
    ];
    let sums = MonthSums::of(sheets.clone(), february, TODAY);
    assert_eq!(
        sums,
        MonthSums {
            last_due_month: month("2027-04"),
            // What is missing in the late one, and the two fees.
            to_receive_cents: 150_000 + 15_000 + 25_000,
            late_cents: 150_000 + 25_000,
            to_transfer_cents: Some(225_000 + 225_000 + 90_000),
            advanced_cents: 10_000,
            excess_cents: 10_000,
            // The other one paid straight to the landlord earned nothing yet.
            fee_to_receive_cents: Some(15_000),
            due_count: 7,
            late_count: 2,
            to_transfer_count: 3,
            fee_to_receive_count: 1,
            to_check_count: 0,
        }
    );
    let only_ours = MonthSums::of(sheets[..5].to_vec(), february, TODAY);
    assert_eq!(only_ours.fee_to_receive_cents, None);
    let to_receive: Vec<_> = sheets
        .iter()
        .map(|sheet| {
            MonthPick::FeeToReceive
                .day_of(&rental, sheet, TODAY)
                .is_some()
        })
        .collect();
    let direct_only = [false, false, false, false, false, true, false, false];
    assert_eq!(to_receive, direct_only);
    let only_direct = MonthSums::of(sheets[5..7].to_vec(), february, TODAY);
    assert_eq!(only_direct.to_transfer_cents, None);
    assert_eq!(only_direct.excess_cents, 0);
    let nothing = MonthSums::of([], february, TODAY);
    assert_eq!(nothing.last_due_month, RentalMonth::of(TODAY));

    let unmanaged = self::rental(NEW_YEAR, |record| record.terms.management = None);
    let early = date!(2027 - 02 - 14);
    let mut received = sheets[3].clone();
    received.account.records.receipts[0].received_on = DUE;
    for (pick, one, today, expected) in [
        (MonthPick::Late, &unmanaged, TODAY, Some(DUE)),
        (MonthPick::ToTransfer, &unmanaged, TODAY, Some(DUE)),
        (MonthPick::LateNotice, &unmanaged, TODAY, None),
        (MonthPick::LateNotice, &rental, TODAY, Some(DUE)),
        (MonthPick::TransferNotice, &unmanaged, TODAY, None),
        (MonthPick::TransferNotice, &rental, early, None),
        (MonthPick::TransferNotice, &rental, TRANSFER, Some(TRANSFER)),
        (MonthPick::DueIn(february), &rental, TODAY, Some(DUE)),
        (MonthPick::DueIn(month("2027-03")), &rental, TODAY, None),
    ] {
        assert_eq!(pick.day_of(one, &received, today), expected, "{pick:?}");
    }
}

/// The one of the table of the spec: by the contract, February up to day 12 is R$ 1.071,43, with R$ 107,14 of fee.
#[test]
fn a_month_kept_whole_after_the_end_is_checked_and_never_hides_a_debt() {
    let whole = rental(NEW_YEAR, |_| {});
    let over = rental(NEW_YEAR, |record| {
        record.ending = ended(date!(2027 - 02 - 12))
    });
    let control = control("2027-01");
    let read = |rental: &Rental, change: &dyn Fn(&mut MonthSheet)| {
        let mut kept = stored(&whole, &control, "2027-02");
        change(&mut kept);
        let sheets = ledger(control.clone(), vec![kept]).sheets(rental, TODAY);
        let mut found = sheets.into_iter();
        found.find(|sheet| sheet.month == month("2027-02")).unwrap()
    };
    let paid = |cents: i64| {
        move |sheet: &mut MonthSheet| {
            sheet.account = account([250_000, 25_000], &[(DUE, cents, 0)]);
        }
    };
    // A late charge never pays the rent.
    let charged = |sheet: &mut MonthSheet| {
        sheet.account = account([250_000, 25_000], &[(DUE, 107_142, 5_000)]);
    };
    let direct = |cents: i64| {
        move |sheet: &mut MonthSheet| {
            paid(cents)(sheet);
            sheet.account.rent_receiver = RentReceiver::Landlord;
        }
    };
    // What was paid, whether it is late, and what counts as late.
    type Change<'a> = &'a dyn Fn(&mut MonthSheet);
    let cases: [(Change, MonthSituation, i64); 8] = [
        (&paid(1), MonthSituation::Late, 107_142),
        (&paid(107_142), MonthSituation::Late, 1),
        (&charged, MonthSituation::Late, 1),
        (&paid(107_143), MonthSituation::Due, 0),
        (&paid(249_999), MonthSituation::Due, 0),
        (&paid(250_000), MonthSituation::Paid, 0),
        (&direct(1), MonthSituation::Late, 10_714),
        (&direct(107_143), MonthSituation::Due, 0),
    ];
    for (change, situation, late_cents) in cases {
        let after = TODAY + Duration::days(30);
        let sheet = read(&over, change);
        assert!(sheet.is_to_check());
        assert_eq!(sheet.situation(after), situation);
        assert_eq!(sheet.late_cents(after), late_cents);
        let is_late = situation == MonthSituation::Late;
        for (pick, is_picked) in [
            (MonthPick::ToCheck, true),
            (MonthPick::Late, is_late),
            (MonthPick::LateNotice, is_late),
        ] {
            let picked = pick.day_of(&over, &sheet, after).is_some();
            assert_eq!(picked, is_picked, "{pick:?} {late_cents}");
        }
        let sums = MonthSums::of([sheet], month("2027-02"), after);
        assert_eq!(
            (sums.late_cents, sums.late_count, sums.to_check_count),
            (late_cents, i64::from(is_late), 1)
        );
    }

    // In force, chosen by somebody, dismissed, or asking more: nothing to check.
    assert!(!read(&whole, &paid(1)).is_to_check());
    let by_now = MonthAmounts::by_contract(&over, &control, month("2027-02"));
    assert_eq!(by_now.total_cents(), 107_143);
    let settled: [&dyn Fn(&mut MonthSheet); 4] = [
        &|sheet| sheet.seen = by_now,
        &|sheet| sheet.account.amounts = by_now,
        &|sheet| sheet.account.is_dismissed = true,
        &|sheet| sheet.account.amounts.rent_cents = 100_000,
    ];
    for change in settled {
        assert!(!read(&over, change).is_to_check());
    }

    // After the last day the contract asks nothing.
    let before = rental(NEW_YEAR, |record| {
        record.ending = ended(date!(2027 - 01 - 20))
    });
    let sheet = read(&before, &|_| {});
    assert!(sheet.is_to_check());
    assert_eq!(
        sheet.situation(TODAY + Duration::days(30)),
        MonthSituation::Due
    );
}

/// The sums of docs/product/rentals-monthly.md, 27.4.
#[test]
fn each_receipt_earns_its_part_of_the_fee_and_a_new_one_never_moves_the_others() {
    let [first, second, third] = [(); 3].map(|()| Uuid::now_v7());
    let fees = |month: [i64; 2], movements: &[(Option<Uuid>, i64)]| {
        account(month, &[]).fee_of_receipts(movements)
    };
    let short = [129_032, 12_903];
    let both = [(Some(first), 50_000), (Some(second), 79_032)];
    assert_eq!(fees(short, &both), [(first, 5_000), (second, 7_903)]);
    assert_eq!(fees(short, &both[..1]), [(first, 5_000)]);
    assert_eq!(fees(short, &both[1..]), [(second, 7_903)]);

    // The rent went down after both, and what was paid in excess went back.
    let round = [100_000, 10_000];
    let back = [both[0], both[1], (None, 29_032)];
    let expected = [(first, 5_000), (second, 5_000)];
    assert_eq!(fees(round, &both), expected);
    assert_eq!(fees(round, &back), expected);

    // It goes back from the newest, and a later receipt has nothing to do with it.
    let later = [back[0], back[1], back[2], (Some(third), 1_000)];
    assert_eq!(
        fees(round, &later),
        [(first, 5_000), (second, 5_000), (third, 0)]
    );
    // The receipt that had been returned was removed afterwards.
    let orphan = [both[0], (None, 60_000), (Some(third), 100_000)];
    assert_eq!(fees(round, &orphan), [(first, 0), (third, 9_000)]);
}

#[test]
fn the_fees_of_the_receipts_add_up_to_the_one_of_the_month() {
    let [first, second, third] = [(); 3].map(|()| Uuid::now_v7());
    for (owed, fee) in [(129_032, 12_903), (100_000, 9_999), (7, 3), (250_000, 0)] {
        let month = account([owed, fee], &[]);
        for paid in [1, owed / 3, owed / 2, owed, owed * 2] {
            let movements = [
                (Some(first), paid),
                (Some(second), paid / 2 + 1),
                (None, paid / 3),
                (Some(third), 5),
            ];
            let total = paid + paid / 2 + 1 - paid / 3 + 5;
            let fees = month.fee_of_receipts(&movements);
            let sum: i64 = fees.iter().map(|(_, cents)| cents).sum();
            assert_eq!(sum, month.earned_fee_cents(total), "{owed} {fee} {paid}");
            assert!(fees.iter().all(|(_, cents)| *cents >= 0));
        }
    }
}
