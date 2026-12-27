use time::macros::{date, datetime};

use super::file::VALUE_MAX;
use super::*;
use crate::enterprise::entities::EntryData;
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};
use crate::test_support::{Catalog, cents};

fn ofx(transactions: &str) -> String {
    format!("OFXHEADER:100\r\n\r\n<OFX><STMTRS>{transactions}</STMTRS></OFX>")
}

fn transaction(date: &str, amount: &str, id: &str, memo: &str) -> String {
    format!("<STMTTRN><DTPOSTED>{date}<TRNAMT>{amount}<FITID>{id}<MEMO>{memo}</STMTTRN>")
}

fn ofx_lines(bytes: &[u8]) -> Vec<StatementLine> {
    match StatementFile::read(bytes) {
        Ok(StatementFile::Ofx(lines)) => lines,
        Ok(StatementFile::Csv(_)) => panic!("read as CSV"),
        Err(error) => panic!("{}", error.body().error.message),
    }
}

fn csv(bytes: &[u8]) -> CsvTable {
    match StatementFile::read(bytes) {
        Ok(StatementFile::Csv(table)) => table,
        Ok(StatementFile::Ofx(_)) => panic!("read as OFX"),
        Err(error) => panic!("{}", error.body().error.message),
    }
}

fn refusal(bytes: &[u8]) -> String {
    let Err(error) = StatementFile::read(bytes) else {
        panic!("accepted");
    };
    let error = error.body().error;
    assert_eq!(error.field.as_deref(), Some("file"));
    error.message
}

const SIGNED: CsvColumns = CsvColumns {
    has_header: true,
    date: 0,
    description: 1,
    amount: AmountColumns::Signed(2),
};

#[test]
fn reads_ofx_1_without_closing_tags_and_ofx_2_as_xml() {
    let first = ofx(&transaction("20261222", "-10.50", "A1", "Café & pão"));
    let second = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?OFX OFXHEADER=\"200\"?>\n\
        <ofx><STMTTRN><DTPOSTED>20261222</DTPOSTED><TRNAMT>-10,50</TRNAMT><FITID>A1</FITID>\
        <NAME>Caf&#233;</NAME><MEMO>Caf&#xE9; &amp; p&#227;o</MEMO></STMTTRN></ofx>";
    for text in [first.as_str(), second] {
        let lines = ofx_lines(text.as_bytes());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].number, 1);
        assert_eq!(lines[0].date, Some(date!(2026 - 12 - 22)));
        assert_eq!(lines[0].cents, Some(-1_050));
        assert_eq!(lines[0].bank_id.as_deref(), Some("A1"));
        assert_eq!(lines[0].description, "Café & pão");
        assert!(lines[0].problem.is_none());
    }
}

#[test]
fn entities_are_read_once_and_an_unknown_one_stays_as_text() {
    let memo = "&amp;lt; &xxe; J&J &#0; &#xFFFFFFFF; &";
    let lines = ofx_lines(ofx(&transaction("20261222", "1", "A", memo)).as_bytes());
    assert_eq!(lines[0].description, "&lt; &xxe; J&J &#xFFFFFFFF; &");
}

#[test]
fn external_entities_and_nested_expansion_are_refused() {
    let body = ofx(&transaction("20261222", "1", "A", "&a;"));
    let body = &body[body.find("<OFX>").unwrap()..];
    for declaration in [
        "<!DOCTYPE OFX SYSTEM \"http://127.0.0.1/x.dtd\">",
        "<!DOCTYPE OFX [<!ENTITY a SYSTEM \"file:///etc/passwd\">]>",
        "<!DOCTYPE OFX [<!ENTITY b \"bb\"><!ENTITY a \"&b;&b;&b;\">]>",
        "<!entity a \"b\">",
    ] {
        let text = format!("<?xml version=\"1.0\"?>{declaration}{body}");
        assert!(refusal(text.as_bytes()).starts_with("Não conseguimos ler"));
    }
}

#[test]
fn what_is_not_a_statement_is_refused_on_the_file() {
    let wrong = "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.";
    let utf_16: Vec<u8> = "Data;Valor\n1;2\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for bytes in [
        b"%PDF-1.7\nabc".as_slice(),
        b"PK\x03\x04\x00\x00",
        b"\xff\xd8\xff\xe0\x00\x10JFIF",
        b"<html><body>a;b</body></html>",
        b"uma linha qualquer",
        utf_16.as_slice(),
    ] {
        assert_eq!(refusal(bytes), wrong);
    }
    for bytes in [b"".as_slice(), b" \r\n", "\u{feff}".as_bytes()] {
        assert_eq!(
            refusal(bytes),
            "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento."
        );
    }
    let one = transaction("20261222", "1", "A", "x");
    let complete = ofx(&one);
    for cut in [
        complete.trim_end_matches("</OFX>"),
        "<OFX><STMTTRN><MEMO>x</OFX>",
        "<OFX><STMTTRN",
    ] {
        assert!(refusal(cut.as_bytes()).starts_with("Não conseguimos ler"));
    }
    for quoted in ["Data;Valor\n\"aberta;1\n", "Data;Valor\n\"a\"b;1\n"] {
        assert_eq!(refusal(quoted.as_bytes()), wrong);
    }
    let late = "a;1\n".repeat(30) + "\"aberta;1\n";
    assert!(refusal(late.as_bytes()).starts_with("Não conseguimos ler"));
}

#[test]
fn a_card_invoice_and_two_accounts_in_one_file_are_refused() {
    let card = ofx("<CCSTMTRS></CCSTMTRS>");
    assert!(refusal(card.as_bytes()).contains("cartão de crédito"));
    let account = |id: &str| format!("<BANKACCTFROM><ACCTID>{id}</BANKACCTFROM>");
    let two = ofx(&(account("1") + &account("2")));
    assert!(refusal(two.as_bytes()).contains("mais de uma conta"));
    let same = ofx(&(account("1") + &account("1") + "<BANKACCTTO><ACCTID>9</BANKACCTTO>"));
    assert!(ofx_lines(same.as_bytes()).is_empty());
}

#[test]
fn size_and_number_of_lines_have_a_limit() {
    let too_many = "O arquivo tem mais de 5.000 linhas. Baixe um período menor.";
    let one = transaction("20261222", "1.00", "A", "x");
    assert_eq!(ofx_lines(ofx(&one.repeat(5_000)).as_bytes()).len(), 5_000);
    assert_eq!(refusal(ofx(&one.repeat(5_001)).as_bytes()), too_many);

    let row = "22/12/2026;Pix;1,00\n";
    let with_header = |rows: usize| format!("Data;Descrição;Valor\n{}", row.repeat(rows));
    let table = csv(with_header(5_000).as_bytes());
    assert_eq!(table.lines(&SIGNED).unwrap().len(), 5_000);
    assert_eq!(refusal(with_header(5_001).as_bytes()), too_many);
    let headless = CsvColumns {
        has_header: false,
        ..SIGNED
    };
    let error = csv(row.repeat(5_001).as_bytes()).lines(&headless);
    assert_eq!(error.err().unwrap().body().error.message, too_many);

    let too_large = "O arquivo passa de 5 MB. Baixe um período menor.";
    assert_eq!(refusal(&vec![b'a'; MAX_BYTES + 1]), too_large);
    for hostile in [";", "<", "\"", "&", "\n", "<a>", "a;"] {
        let bytes = hostile.repeat(MAX_BYTES / hostile.len());
        assert!(StatementFile::read(bytes.as_bytes()).is_err());
    }
    let long = "&".repeat(VALUE_MAX);
    let lines = ofx_lines(ofx(&transaction("20261222", "1", &long, &long)).as_bytes());
    assert_eq!(lines[0].description.chars().count(), DESCRIPTION_MAX);
    assert_eq!(lines[0].bank_id.as_ref().unwrap().len(), BANK_ID_MAX);
}

#[test]
fn a_value_has_a_limit_wherever_it_is() {
    let unreadable =
        "Não conseguimos ler este arquivo. Baixe de novo no banco ou tente o outro formato.";
    let wrong = "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.";
    let fits = "a ".repeat(VALUE_MAX / 2);
    let long = fits.clone() + "a";
    for (date, amount, id, memo) in [
        (long.as_str(), "1", "A", "x"),
        ("20261222", long.as_str(), "A", "x"),
        ("20261222", "1", long.as_str(), "x"),
        ("20261222", "1", "A", long.as_str()),
    ] {
        let text = ofx(&transaction(date, amount, id, memo));
        assert_eq!(refusal(text.as_bytes()), unreadable);
    }
    let headless = CsvColumns {
        has_header: false,
        ..SIGNED
    };
    let rows = "22/12/2026;Pix;1,00\n".repeat(30);
    for (quote, value, is_accepted) in [
        ("", &fits, true),
        ("\"", &fits, true),
        ("", &long, false),
        ("\"", &long, false),
    ] {
        let text = format!("{rows}22/12/2026;{quote}{value}{quote};1,00\n");
        if is_accepted {
            assert_eq!(csv(text.as_bytes()).lines(&headless).unwrap().len(), 31);
        } else {
            assert_eq!(refusal(text.as_bytes()), unreadable);
        }
    }
    let first = format!("22/12/2026;{};1,00\n", "/ ".repeat(MAX_BYTES / 2 - 20));
    assert_eq!(refusal(first.as_bytes()), wrong);
}

#[test]
fn csv_is_read_in_both_encodings_and_with_the_three_separators() {
    let expected = ["Padaria São João", "Água; luz, e \"gás\""];
    for separator in [";", ",", "\t"] {
        let text = format!(
            "Data{separator}Descrição{separator}Valor\r\n\
             22/12/2026{separator}Padaria São João{separator}\"-1.234,56\"\r\n\r\n\
             2026-12-23{separator}\"Água; luz, e \"\"gás\"\"\"{separator}1234.56"
        );
        let windows_1252: Vec<u8> = text.chars().map(|c| u8::try_from(c).unwrap()).collect();
        let marked = format!("\u{feff}{text}");
        for bytes in [text.as_bytes(), marked.as_bytes(), windows_1252.as_slice()] {
            let lines = csv(bytes).lines(&SIGNED).unwrap();
            let descriptions: Vec<_> = lines.iter().map(|line| &line.description).collect();
            assert_eq!(descriptions, expected);
            let read: Vec<_> = lines.iter().map(|line| (line.date, line.cents)).collect();
            assert_eq!(
                read,
                [
                    (Some(date!(2026 - 12 - 22)), Some(-123_456)),
                    (Some(date!(2026 - 12 - 23)), Some(123_456)),
                ]
            );
        }
    }
    let table = csv(b"22/12/2026;\x80 \x96 \x93a\x94;1,00\n");
    assert_eq!(table.sample()[0][1], "€ – “a”");
}

#[test]
fn one_bad_line_says_why_and_does_not_stop_the_others() {
    let table = csv(
        "Data;Descrição;Valor\n31/02/2026;a;1,00\n22/12/2026;b;1.234\n22/12/2026;c\n\
         22/12/2026;d;0,00\n;e;abc\n22/12/2026;;5,00\n"
            .as_bytes(),
    );
    let lines = table.lines(&SIGNED).unwrap();
    let problems: Vec<_> = lines.iter().map(|line| line.problem.as_deref()).collect();
    assert_eq!(
        problems,
        [
            Some("Data inválida: 31/02/2026"),
            Some("Valor com duas leituras: 1.234"),
            Some("Sem valor"),
            Some("Valor zerado"),
            Some("Sem data"),
            None,
        ]
    );
    assert_eq!(lines[5].description, "Sem descrição");
    assert_eq!(lines[0].cents, Some(100));
}

#[test]
fn credit_and_debit_may_come_apart() {
    let table = csv(
        "Data;Histórico;Crédito;Débito\n22/12/2026;a;10,00;\n22/12/2026;b;0,00;20,00\n\
         22/12/2026;c;;-30,00\n22/12/2026;d;1,00;2,00\n22/12/2026;e;-1,00;\n22/12/2026;f;;\n"
            .as_bytes(),
    );
    let suggestion = CsvSuggestion {
        has_header: true,
        date: Some(0),
        description: Some(1),
        amount: None,
        credit: Some(2),
        debit: Some(3),
    };
    assert_eq!(table.suggestion(), suggestion);
    let columns = CsvColumns {
        amount: AmountColumns::Split {
            credit: 2,
            debit: 3,
        },
        ..SIGNED
    };
    let lines = table.lines(&columns).unwrap();
    let cents: Vec<_> = lines.iter().map(|line| line.cents).collect();
    let expected = [Some(1_000), Some(-2_000), Some(-3_000), None, None, None];
    assert_eq!(cents, expected);
}

#[test]
fn columns_are_suggested_by_name_and_checked_when_chosen() {
    let table = csv("Data Lançamento,Valor,Identificador,Descrição\n22/12/2026,1,x,y\n".as_bytes());
    let suggestion = table.suggestion();
    assert_eq!(suggestion.date, Some(0));
    assert_eq!(suggestion.amount, Some(1));
    assert_eq!(suggestion.description, Some(3));
    let headless = csv(b"22/12/2026;Pix;1,00\n");
    assert_eq!(headless.suggestion(), CsvSuggestion::default());

    for (columns, expected) in [
        (CsvColumns { date: 4, ..SIGNED }, "date_column"),
        (
            CsvColumns {
                description: 0,
                ..SIGNED
            },
            "description_column",
        ),
        (
            CsvColumns {
                amount: AmountColumns::Signed(1),
                ..SIGNED
            },
            "amount_column",
        ),
        (
            CsvColumns {
                amount: AmountColumns::Split {
                    credit: 2,
                    debit: 2,
                },
                ..SIGNED
            },
            "debit_column",
        ),
    ] {
        let error = table.lines(&columns).err().unwrap();
        assert_eq!(error.body().error.field.as_deref(), Some(expected));
    }
}

struct Ledger {
    catalog: Catalog,
    history: StatementHistory,
}

impl Ledger {
    fn new() -> Self {
        Self {
            catalog: Catalog::new(),
            history: StatementHistory::default(),
        }
    }

    fn add(&mut self, group: EntryGroup, day: Date, amount: i64) -> Uuid {
        let data = EntryData {
            date: day,
            amount: cents(amount),
            status: EntryStatus::Settled,
            ..self.catalog.entry(group)
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        self.history.entries.push(entry.clone());
        entry.id()
    }

    fn commission(&mut self, day: Date, amount: i64, status: EntryStatus) -> CheckedLine {
        let data = EntryData {
            date: day,
            amount: cents(amount),
            status,
            origin: EntryOrigin::Commission(Uuid::now_v7()),
            ..self.catalog.entry(EntryGroup::Income)
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        self.history.entries.push(entry.clone());
        CheckedLine {
            situation: Similar,
            similar: Some(entry.id()),
        }
    }

    fn payment(&mut self, day: Date, amount: i64, origin: EntryOrigin) -> CheckedLine {
        let data = EntryData {
            date: day,
            amount: cents(amount),
            status: EntryStatus::Settled,
            origin,
            ..self.catalog.entry(EntryGroup::Expense)
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        self.history.entries.push(entry.clone());
        CheckedLine {
            situation: Similar,
            similar: Some(entry.id()),
        }
    }

    fn invoice(&mut self, paid_on: Date, total: i64) -> CheckedLine {
        let payment_id = Uuid::now_v7();
        self.history.invoices.push(PaidInvoice {
            payment_id,
            card: "Cartão".into(),
            paid_on,
            total,
        });
        CheckedLine {
            situation: Similar,
            similar: Some(payment_id),
        }
    }

    fn import(&mut self, day: Date, amount: i64, bank_id: &str) {
        let entry_id = self.add(EntryGroup::Expense, day, amount);
        self.history.imported.push(ImportedLine {
            entry_id,
            bank_id: bank_id.into(),
            date: day,
            cents: -amount,
        });
    }

    fn check(&self, transactions: &[(&str, &str, &str)]) -> Vec<CheckedLine> {
        let text: String = transactions
            .iter()
            .map(|(day, amount, id)| transaction(day, amount, id, "x"))
            .collect();
        let statement = NewStatement {
            workspace_id: self.catalog.book.workspace_id,
            book_id: self.catalog.book.book_id,
            account_id: self.catalog.account,
            user_id: Uuid::now_v7(),
            format: StatementFormat::Ofx,
            lines: ofx_lines(ofx(&text).as_bytes()),
        };
        StatementImport::new(statement, datetime!(2026-12-23 12:00 UTC))
            .unwrap()
            .checked(&self.history)
    }

    fn situations(&self, transactions: &[(&str, &str, &str)]) -> Vec<LineSituation> {
        let checked = self.check(transactions);
        checked.iter().map(|line| line.situation).collect()
    }
}

use LineSituation::{AlreadyImported, Error, New, Similar};

#[test]
fn already_imported_needs_the_identifier_the_date_and_the_amount() {
    let mut ledger = Ledger::new();
    ledger.import(date!(2026 - 12 - 10), 5_000, "A1");
    assert_eq!(
        ledger.situations(&[
            ("20261210", "-50.00", "A1"),
            ("20261210", "-50.01", "A1"),
            ("20261220", "-50.00", "A1"),
            ("20261210", "50.00", "A1"),
            ("20261210", "abc", "A1"),
        ]),
        [AlreadyImported, New, New, New, Error]
    );
    assert_eq!(
        ledger.situations(&[("20261210", "-50.00", "B7")]),
        [Similar],
        "the same movement under another identifier"
    );
}

#[test]
fn a_line_whose_entry_waits_again_shows_that_entry_and_any_other_stays_imported() {
    type Change = fn(&mut EntryData);
    let day = date!(2026 - 12 - 22);
    let changes: [(Change, bool); 6] = [
        (|_| {}, true),
        (|data| data.date = date!(2027 - 03 - 10), true),
        (|data| data.amount = cents(9_000), false),
        (|data| data.transfer_id = Some(Uuid::now_v7()), false),
        (|data| data.status = EntryStatus::Cancelled, false),
        (|data| data.status = EntryStatus::Settled, false),
    ];
    for (index, (change, waits)) in changes.into_iter().enumerate() {
        let mut ledger = Ledger::new();
        let mut data = EntryData {
            date: day,
            amount: cents(10_000),
            status: EntryStatus::Pending,
            origin: EntryOrigin::Statement,
            ..ledger.catalog.entry(EntryGroup::Expense)
        };
        change(&mut data);
        let entry = Entry::new(&ledger.catalog.book, data).unwrap();
        let entry_id = entry.id();
        ledger.history.entries.push(entry);
        ledger.history.imported.push(ImportedLine {
            entry_id,
            bank_id: "A".into(),
            date: day,
            cents: -10_000,
        });
        let expected = if waits {
            CheckedLine {
                situation: Similar,
                similar: Some(entry_id),
            }
        } else {
            AlreadyImported.into()
        };
        // The other line is something else: one entry never explains two.
        let lines = [("20261222", "-100.00", "A"), ("20261222", "-100.00", "B")];
        assert_eq!(ledger.check(&lines), [expected, New.into()], "case {index}");
    }
}

#[test]
fn a_repeated_identifier_explains_only_as_many_lines_as_were_imported() {
    let mut ledger = Ledger::new();
    ledger.import(date!(2026 - 12 - 10), 5_000, "0");
    let twice = [("20261210", "-50.00", "0"); 2];
    assert_eq!(ledger.situations(&twice), [AlreadyImported, New]);
    ledger.import(date!(2026 - 12 - 10), 5_000, "0");
    assert_eq!(ledger.situations(&twice), [AlreadyImported; 2]);
}

#[test]
fn an_entry_up_to_3_days_apart_explains_one_line_and_the_nearest_first() {
    let mut ledger = Ledger::new();
    let entry = ledger.add(EntryGroup::Expense, date!(2026 - 12 - 10), 5_000);
    let similar = CheckedLine {
        situation: Similar,
        similar: Some(entry),
    };
    let purchases = [("20261208", "-50.00", "A"), ("20261210", "-50.00", "B")];
    assert_eq!(ledger.check(&purchases), [New.into(), similar]);
    let equal = [("20261210", "-50.00", "A"), ("20261210", "-50.00", "B")];
    assert_eq!(ledger.check(&equal), [similar, New.into()]);
    for (day, expected) in [
        ("20261207", Similar),
        ("20261213", Similar),
        ("20261206", New),
        ("20261214", New),
    ] {
        assert_eq!(ledger.situations(&[(day, "-50.00", "A")]), [expected]);
    }
    assert_eq!(ledger.situations(&[("20261210", "50.00", "A")]), [New]);
}

#[test]
fn an_awaited_commission_explains_what_came_in_up_to_60_days_apart() {
    let mut ledger = Ledger::new();
    let awaited = ledger.commission(date!(2026 - 10 - 10), 500_000, EntryStatus::Pending);
    for (day, amount, expected) in [
        ("20261010", "5000.00", awaited),
        ("20261014", "5000.00", awaited),
        ("20261006", "5000.00", awaited),
        ("20261209", "5000.00", awaited),
        ("20260811", "5000.00", awaited),
        ("20261210", "5000.00", New.into()),
        ("20260810", "5000.00", New.into()),
        ("20261014", "4999.99", New.into()),
        ("20261014", "-5000.00", New.into()),
    ] {
        let line = [(day, amount, "A")];
        assert_eq!(ledger.check(&line), [expected], "{day} {amount}");
    }
}

#[test]
fn a_share_to_pass_on_explains_what_went_out_up_to_60_days_apart() {
    for (status, kind, far) in [
        (EntryStatus::Pending, SimilarKind::AwaitedShare, Similar),
        (EntryStatus::Settled, SimilarKind::Other, New),
    ] {
        let mut ledger = Ledger::new();
        let data = EntryData {
            date: date!(2026 - 10 - 10),
            amount: cents(400_000),
            status,
            origin: EntryOrigin::CommissionShare(Uuid::now_v7()),
            ..ledger.catalog.entry(EntryGroup::Expense)
        };
        let share = Entry::new(&ledger.catalog.book, data).unwrap();
        assert_eq!(SimilarKind::of(&share), kind);
        assert!(!share.is_awaited());
        ledger.history.entries.push(share);
        for (day, amount, expected) in [
            ("20261011", "-4000.00", Similar),
            ("20261209", "-4000.00", far),
            ("20261210", "-4000.00", New),
            ("20261011", "4000.00", New),
        ] {
            assert_eq!(ledger.situations(&[(day, amount, "A")]), [expected]);
        }
    }
}

#[test]
fn a_fee_of_a_rental_is_searched_as_far_as_its_confirmation_asks() {
    for (description, near, far) in [
        (
            "Taxa de administração, IM-0042, outubro de 2026",
            ["20261020", "20260930"],
            ["20261021", "20260929"],
        ),
        (
            "Comissão da locação, IM-0042, outubro de 2026",
            ["20261209", "20260811"],
            ["20261210", "20260810"],
        ),
    ] {
        let mut ledger = Ledger::new();
        let data = EntryData {
            date: date!(2026 - 10 - 10),
            description: description.into(),
            amount: cents(25_000),
            status: EntryStatus::Settled,
            origin: EntryOrigin::RentalFee(Uuid::now_v7()),
            ..ledger.catalog.entry(EntryGroup::Income)
        };
        let fee = Entry::new(&ledger.catalog.book, data).unwrap();
        ledger.history.entries.push(fee);
        for (days, expected) in [(near, Similar), (far, New)] {
            for day in days {
                let line = [(day, "250.00", "A")];
                assert_eq!(ledger.situations(&line), [expected], "{description} {day}");
            }
        }
    }
}

#[test]
fn only_a_commission_still_awaited_is_searched_beyond_3_days() {
    let mut ledger = Ledger::new();
    ledger.commission(date!(2026 - 10 - 10), 500_000, EntryStatus::Settled);
    ledger.add(EntryGroup::Income, date!(2026 - 10 - 10), 500_000);
    let line = [("20261014", "5000.00", "A")];
    assert_eq!(ledger.situations(&line), [New]);
}

#[test]
fn an_awaited_commission_linked_to_a_transfer_is_only_a_similar_entry() {
    let mut ledger = Ledger::new();
    let data = EntryData {
        date: date!(2026 - 10 - 10),
        amount: cents(500_000),
        status: EntryStatus::Pending,
        origin: EntryOrigin::Commission(Uuid::now_v7()),
        ..ledger.catalog.entry(EntryGroup::Income)
    };
    let awaited = Entry::new(&ledger.catalog.book, data.clone()).unwrap();
    assert_eq!(SimilarKind::of(&awaited), SimilarKind::AwaitedCommission);
    let transfer_id = Some(Uuid::now_v7());
    let linked = Entry::new(
        &ledger.catalog.book,
        EntryData {
            transfer_id,
            ..data
        },
    )
    .unwrap();
    assert_eq!(SimilarKind::of(&linked), SimilarKind::Other);
    ledger.history.entries.push(linked);
    // Its money is in the book, so a line of about the same day still starts unticked.
    let near = [("20261013", "5000.00", "A")];
    assert_eq!(ledger.situations(&near), [Similar]);
    let far = [("20261014", "5000.00", "A")];
    assert_eq!(ledger.situations(&far), [New]);
}

#[test]
fn each_awaited_installment_explains_one_line_and_the_nearest_first() {
    let mut ledger = Ledger::new();
    let first = ledger.commission(date!(2026 - 10 - 10), 500_000, EntryStatus::Pending);
    let second = ledger.commission(date!(2026 - 11 - 10), 500_000, EntryStatus::Pending);
    let near = [("20261020", "5000.00", "A"), ("20261115", "5000.00", "B")];
    assert_eq!(ledger.check(&near), [first, second]);
    let three = [
        ("20261020", "5000.00", "A"),
        ("20261020", "5000.00", "B"),
        ("20261115", "5000.00", "C"),
    ];
    assert_eq!(ledger.check(&three), [first, New.into(), second]);
}

#[test]
fn an_entry_up_to_3_days_apart_comes_before_an_awaited_commission() {
    let mut ledger = Ledger::new();
    let awaited = ledger.commission(date!(2026 - 10 - 10), 500_000, EntryStatus::Pending);
    let typed = CheckedLine {
        situation: Similar,
        similar: Some(ledger.add(EntryGroup::Income, date!(2026 - 10 - 20), 500_000)),
    };
    let lines = [("20261020", "5000.00", "A"), ("20261021", "5000.00", "B")];
    assert_eq!(ledger.check(&lines), [typed, awaited]);
}

#[test]
fn a_payment_recorded_here_explains_what_went_out_up_to_10_days_apart() {
    let id = Uuid::now_v7();
    for origin in [EntryOrigin::Charge(id), EntryOrigin::Loan(id)] {
        let mut ledger = Ledger::new();
        let paid = ledger.payment(date!(2026 - 10 - 20), 120_000, origin);
        for (day, amount, expected) in [
            ("20261020", "-1200.00", paid),
            ("20261010", "-1200.00", paid),
            ("20261030", "-1200.00", paid),
            ("20261009", "-1200.00", New.into()),
            ("20261031", "-1200.00", New.into()),
            ("20261015", "-1200.01", New.into()),
            ("20261015", "1200.00", New.into()),
        ] {
            let line = [(day, amount, "A")];
            assert_eq!(ledger.check(&line), [expected], "{day} {amount}");
        }
        let months = [("20261018", "-1200.00", "A"), ("20261118", "-1200.00", "B")];
        assert_eq!(ledger.check(&months), [paid, New.into()]);
    }
}

#[test]
fn the_payment_of_an_invoice_explains_one_line_up_to_3_days_apart() {
    let mut ledger = Ledger::new();
    let paid = ledger.invoice(date!(2026 - 10 - 20), 250_000);
    for (day, amount, expected) in [
        ("20261020", "-2500.00", paid),
        ("20261017", "-2500.00", paid),
        ("20261023", "-2500.00", paid),
        ("20261016", "-2500.00", New.into()),
        ("20261024", "-2500.00", New.into()),
        ("20261020", "-2500.01", New.into()),
        ("20261020", "2500.00", New.into()),
    ] {
        let line = [(day, amount, "A")];
        assert_eq!(ledger.check(&line), [expected], "{day} {amount}");
    }
    let twice = [("20261020", "-2500.00", "A"), ("20261020", "-2500.00", "B")];
    assert_eq!(ledger.check(&twice), [paid, New.into()]);
}

#[test]
fn a_purchase_on_a_card_never_explains_a_line_of_the_account() {
    let mut ledger = Ledger::new();
    let data = EntryData {
        date: date!(2026 - 10 - 20),
        amount: cents(5_000),
        ..ledger.catalog.card_entry()
    };
    let purchase = Entry::new(&ledger.catalog.book, data).unwrap();
    ledger.history.entries.push(purchase);
    let line = [("20261020", "-50.00", "A")];
    assert_eq!(ledger.situations(&line), [New]);
}

#[test]
fn each_line_takes_the_nearest_whatever_its_kind() {
    let mut ledger = Ledger::new();
    let charge = EntryOrigin::Charge(Uuid::now_v7());
    let near = ledger.payment(date!(2026 - 10 - 18), 5_000, charge);
    let far = ledger.payment(date!(2026 - 10 - 11), 5_000, charge);
    let invoice = ledger.invoice(date!(2026 - 10 - 20), 5_000);
    let lines = [
        ("20261020", "-50.00", "A"),
        ("20261020", "-50.00", "B"),
        ("20261020", "-50.00", "C"),
        ("20261020", "-50.00", "D"),
    ];
    assert_eq!(ledger.check(&lines), [invoice, near, far, New.into()]);
}
