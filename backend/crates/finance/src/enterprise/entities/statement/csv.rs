use std::collections::HashMap;

use shared_kernel::UseCaseError;

use super::StatementLine;
use super::file::{MAX_LINES, VALUE_MAX, too_many_lines, unreadable, wrong_type};
use super::reading::{cents, date};

const DELIMITERS: [char; 3] = [';', '\t', ','];
const SNIFFED_ROWS: usize = 20;
const MAX_COLUMNS: usize = 50;
const SAMPLE_ROWS: usize = 5;

pub struct CsvTable {
    rows: Vec<Vec<String>>,
    columns: usize,
}

#[derive(Clone, Copy)]
pub enum AmountColumns {
    Signed(usize),
    Split { credit: usize, debit: usize },
}

#[derive(Clone, Copy)]
pub struct CsvColumns {
    pub has_header: bool,
    pub date: usize,
    pub description: usize,
    pub amount: AmountColumns,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CsvSuggestion {
    pub has_header: bool,
    pub date: Option<usize>,
    pub description: Option<usize>,
    pub amount: Option<usize>,
    pub credit: Option<usize>,
    pub debit: Option<usize>,
}

impl CsvTable {
    pub fn read(text: &str) -> Result<Self, UseCaseError> {
        let mut best = (0, None);
        for delimiter in DELIMITERS {
            let rows = records(text, delimiter, SNIFFED_ROWS).unwrap_or_default();
            let regular = regular_rows(&rows);
            if regular > best.0 {
                best = (regular, Some(delimiter));
            }
        }
        let delimiter = best.1.ok_or_else(wrong_type)?;
        let rows = records(text, delimiter, MAX_LINES + 2)?;
        if rows.len() > MAX_LINES + 1 {
            return Err(too_many_lines());
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
        Ok(Self { rows, columns })
    }

    pub fn sample(&self) -> &[Vec<String>] {
        &self.rows[..self.rows.len().min(SAMPLE_ROWS)]
    }

    pub fn suggestion(&self) -> CsvSuggestion {
        let Some(first) = self.rows.first() else {
            return CsvSuggestion::default();
        };
        if first.iter().any(|cell| date(cell).is_ok()) {
            return CsvSuggestion::default();
        }
        let names: Vec<String> = first.iter().map(|cell| folded(cell)).collect();
        let mut used = Vec::new();
        let mut find = |words: &[&str]| {
            let column = words.iter().find_map(|word| {
                (0..names.len())
                    .find(|column| !used.contains(column) && names[*column].contains(word))
            });
            used.extend(column);
            column
        };
        let date = find(&["data", "date"]);
        let amount = find(&["valor", "amount", "quantia"]);
        let split = amount.is_none().then(|| {
            let credit = find(&["credito", "entrada"])?;
            Some((credit, find(&["debito", "saida"])?))
        });
        let split = split.flatten();
        CsvSuggestion {
            has_header: true,
            date,
            description: find(&["descri", "histor", "title", "memo", "detalhe", "lancamento"]),
            amount,
            credit: split.map(|(credit, _)| credit),
            debit: split.map(|(_, debit)| debit),
        }
    }

    pub fn lines(&self, columns: &CsvColumns) -> Result<Vec<StatementLine>, UseCaseError> {
        self.ensure_columns(columns)?;
        let rows = &self.rows[usize::from(columns.has_header).min(self.rows.len())..];
        if rows.len() > MAX_LINES {
            return Err(too_many_lines());
        }
        Ok((1..)
            .zip(rows)
            .map(|(number, row)| {
                let cell = |column: usize| row.get(column).map_or("", String::as_str);
                let amount = match columns.amount {
                    AmountColumns::Signed(column) => cents(cell(column)),
                    AmountColumns::Split { credit, debit } => {
                        split_cents(cell(credit), cell(debit))
                    }
                };
                StatementLine::read(
                    number,
                    date(cell(columns.date)),
                    cell(columns.description),
                    amount,
                )
            })
            .collect())
    }

    fn ensure_columns(&self, columns: &CsvColumns) -> Result<(), UseCaseError> {
        let mut chosen = vec![
            ("date_column", columns.date),
            ("description_column", columns.description),
        ];
        match columns.amount {
            AmountColumns::Signed(column) => chosen.push(("amount_column", column)),
            AmountColumns::Split { credit, debit } => {
                chosen.extend([("credit_column", credit), ("debit_column", debit)]);
            }
        }
        for (index, (field, column)) in chosen.iter().enumerate() {
            if *column >= self.columns {
                return Err(UseCaseError::validation(
                    field,
                    "Escolha uma coluna do arquivo.",
                ));
            }
            if chosen[..index].iter().any(|(_, used)| used == column) {
                return Err(UseCaseError::validation(field, "Esta coluna já foi usada."));
            }
        }
        Ok(())
    }
}

fn split_cents(credit: &str, debit: &str) -> Result<i64, String> {
    let read = |text: &str| match text.trim() {
        "" => Ok(0),
        text => cents(text),
    };
    match (read(credit)?, read(debit)?) {
        (credit, 0) if credit >= 0 => Ok(credit),
        (0, debit) => Ok(-debit.abs()),
        (_, 0) => Err("Entrada com valor negativo".into()),
        _ => Err("Entrada e saída na mesma linha".into()),
    }
}

fn folded(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn regular_rows(rows: &[Vec<String>]) -> usize {
    let mut widths: HashMap<usize, usize> = HashMap::new();
    for row in rows.iter().filter(|row| row.len() > 1) {
        *widths.entry(row.len()).or_default() += 1;
    }
    widths.into_values().max().unwrap_or_default()
}

fn records(text: &str, delimiter: char, limit: usize) -> Result<Vec<Vec<String>>, UseCaseError> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut is_quoted = false;
    let mut chars = text.chars().peekable();
    while rows.len() < limit {
        if cell.len() > VALUE_MAX {
            return Err(unreadable());
        }
        let next = chars.next();
        if is_quoted {
            match next {
                None => return Err(unreadable()),
                Some('"') if chars.next_if_eq(&'"').is_some() => cell.push('"'),
                Some('"') => {
                    is_quoted = false;
                    let ends = |c: &char| *c == delimiter || matches!(c, '\r' | '\n');
                    if chars.peek().is_some_and(|c| !ends(c)) {
                        return Err(unreadable());
                    }
                }
                Some(c) => cell.push(c),
            }
            continue;
        }
        match next {
            Some('"') if cell.trim().is_empty() => {
                cell.clear();
                is_quoted = true;
            }
            Some(c) if c == delimiter => {
                row.push(std::mem::take(&mut cell));
                if row.len() == MAX_COLUMNS {
                    return Err(unreadable());
                }
            }
            None | Some('\r' | '\n') => {
                row.push(std::mem::take(&mut cell));
                let done = std::mem::take(&mut row);
                if done.iter().any(|cell| !cell.trim().is_empty()) {
                    rows.push(done);
                }
                if next.is_none() {
                    break;
                }
            }
            Some(c) => cell.push(c),
        }
    }
    Ok(rows)
}
