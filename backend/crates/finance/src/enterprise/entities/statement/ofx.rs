use std::collections::BTreeSet;

use shared_kernel::UseCaseError;

use super::file::{MAX_LINES, VALUE_MAX, too_many_lines, unreadable, wrong_type};
use super::reading::{cents, clean, ofx_date};
use super::{BANK_ID_MAX, StatementLine};
use crate::enterprise::value_objects::text::DESCRIPTION_MAX;

const ENTITY_MAX: usize = 10;

#[derive(Default)]
struct Draft<'a> {
    date: &'a str,
    amount: &'a str,
    bank_id: &'a str,
    name: &'a str,
    memo: &'a str,
}

impl Draft<'_> {
    fn line(&self, number: usize) -> StatementLine {
        let name = clean(&unescaped(self.name), DESCRIPTION_MAX);
        let memo = clean(&unescaped(self.memo), DESCRIPTION_MAX);
        let description = if name.is_empty() || memo.contains(&name) {
            memo
        } else if memo.is_empty() || name.contains(&memo) {
            name
        } else {
            format!("{name} - {memo}")
        };
        let bank_id = clean(&unescaped(self.bank_id), BANK_ID_MAX);
        StatementLine {
            bank_id: Some(bank_id).filter(|id| !id.is_empty()),
            ..StatementLine::read(
                number,
                ofx_date(self.date),
                &description,
                cents(self.amount),
            )
        }
    }
}

pub fn read(text: &str) -> Result<Vec<StatementLine>, UseCaseError> {
    let mut lines = Vec::new();
    let mut accounts = BTreeSet::new();
    let mut draft: Option<Draft> = None;
    let (mut is_ofx, mut is_complete, mut in_account) = (false, false, false);
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let tag = &rest[start + 1..];
        let end = tag.find('>').ok_or_else(unreadable)?;
        rest = &tag[end + 1..];
        let value = rest[..rest.find('<').unwrap_or(rest.len())].trim();
        if tag.starts_with('!') || value.len() > VALUE_MAX {
            return Err(unreadable());
        }
        let name = tag[..end].split_whitespace().next().unwrap_or_default();
        match (name.to_ascii_uppercase().as_str(), &mut draft) {
            ("OFX", _) => is_ofx = true,
            ("/OFX", _) => is_complete = true,
            ("CCSTMTRS", _) => {
                return Err(UseCaseError::validation(
                    "file",
                    "Este arquivo é de cartão de crédito. Lance as compras em Lançamentos.",
                ));
            }
            ("BANKACCTFROM", _) => in_account = true,
            ("/BANKACCTFROM", _) => in_account = false,
            ("ACCTID", _) if in_account => {
                accounts.insert(value);
                if accounts.len() > 1 {
                    return Err(UseCaseError::validation(
                        "file",
                        "O arquivo tem mais de uma conta. Baixe o extrato de uma conta por vez.",
                    ));
                }
            }
            ("STMTTRN" | "/STMTTRN", _) => {
                if let Some(done) = draft.take() {
                    if lines.len() == MAX_LINES {
                        return Err(too_many_lines());
                    }
                    lines.push(done.line(lines.len() + 1));
                }
                draft = (!name.starts_with('/')).then(Draft::default);
            }
            ("DTPOSTED", Some(draft)) => draft.date = value,
            ("TRNAMT", Some(draft)) => draft.amount = value,
            ("FITID", Some(draft)) => draft.bank_id = value,
            ("NAME", Some(draft)) => draft.name = value,
            ("MEMO", Some(draft)) => draft.memo = value,
            _ => {}
        }
    }
    if !is_ofx {
        return Err(wrong_type());
    }
    if !is_complete || draft.is_some() {
        return Err(unreadable());
    }
    Ok(lines)
}

fn unescaped(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.bytes().take(ENTITY_MAX).position(|byte| byte == b';');
        let decoded = end.and_then(|end| Some((entity(&rest[1..end])?, end)));
        let (character, length) = decoded.map_or(('&', 1), |(c, end)| (c, end + 1));
        result.push(character);
        rest = &rest[length..];
    }
    result.push_str(rest);
    result
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let code = name.strip_prefix('#')?;
            let code = match code.strip_prefix(['x', 'X']) {
                Some(code) => u32::from_str_radix(code, 16),
                None => code.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}
