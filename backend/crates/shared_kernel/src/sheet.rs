use time::Date;
use uuid::Uuid;

/// The signs that a spreadsheet runs, with the wide ones of an Asian keyboard. The same rule is in `lib/formula/csv.ts`.
const RUNS: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Text(String),
    Date(Date),
    Cents(i64),
}

impl<T: Into<Cell>> From<Option<T>> for Cell {
    fn from(value: Option<T>) -> Self {
        value.map_or(Cell::Empty, Into::into)
    }
}

impl From<String> for Cell {
    fn from(value: String) -> Self {
        Cell::Text(value)
    }
}

impl From<&str> for Cell {
    fn from(value: &str) -> Self {
        Cell::Text(value.into())
    }
}

impl From<Date> for Cell {
    fn from(value: Date) -> Self {
        Cell::Date(value)
    }
}

/// Some rows of a sheet, by id. `next` is where the following ones start, and `None` at the end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetPage {
    pub rows: Vec<Vec<Cell>>,
    pub next: Option<Uuid>,
}

/// As Excel in Portuguese opens it: `;` between cells, comma in the decimals, and the mark that keeps the accents.
pub fn csv_heading(columns: &[&str]) -> String {
    let cells: Vec<String> = columns.iter().map(|name| text(name)).collect();
    format!("\u{feff}{}\r\n", cells.join(";"))
}

pub fn csv_line(row: &[Cell]) -> String {
    let cells: Vec<String> = row.iter().map(cell).collect();
    format!("{}\r\n", cells.join(";"))
}

fn cell(value: &Cell) -> String {
    match value {
        Cell::Empty => String::new(),
        Cell::Text(value) => text(value),
        Cell::Date(date) => format!(
            "{:02}/{:02}/{}",
            date.day(),
            u8::from(date.month()),
            date.year()
        ),
        Cell::Cents(cents) => {
            let sign = if *cents < 0 { "-" } else { "" };
            let cents = cents.unsigned_abs();
            format!("{sign}{},{:02}", cents / 100, cents % 100)
        }
    }
}

/// Always between quotes, so that a program that splits by comma does not start a cell in the middle of it. The quotes
/// do not stop a formula. An apostrophe does.
fn text(value: &str) -> String {
    let written = value.trim_start_matches(|sign: char| sign.is_whitespace() || sign == '\u{feff}');
    let starts_a_formula = value.starts_with(['\t', '\r', '\n']) || written.starts_with(RUNS);
    let guard = if starts_a_formula { "'" } else { "" };
    format!("\"{guard}{}\"", value.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn no_text_starts_a_formula_nor_leaves_its_cell() {
        for value in [
            "=1+1", "+55", "-1", "@x", "＝1", "＋1", "－1", "＠x", "  =1", "\u{a0}=1", "\n=1",
            "\tx", "\rx", "\nx",
        ] {
            assert_eq!(text(value), format!("\"'{value}\""));
        }
        assert_eq!(text("Ana; \"a\nb\""), "\"Ana; \"\"a\nb\"\"\"");
        assert_eq!(text("a=1"), "\"a=1\"");
        assert_eq!(csv_heading(&["=a", "b"]), "\u{feff}\"'=a\";\"b\"\r\n");
    }

    #[test]
    fn amounts_and_dates_are_written_as_in_brazil() {
        let row = [
            Cell::Cents(123_456),
            Cell::Cents(-5),
            Cell::from(date!(2026 - 01 - 09)),
            Cell::Empty,
            Cell::from(Some("x")),
        ];
        assert_eq!(csv_line(&row), "1234,56;-0,05;09/01/2026;;\"x\"\r\n");
    }
}
