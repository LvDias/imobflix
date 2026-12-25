use shared_kernel::UseCaseError;

use super::{CsvTable, StatementLine, ofx};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_LINES: usize = 5_000;
pub const VALUE_MAX: usize = 2 * 1024;

const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub enum StatementFile {
    Ofx(Vec<StatementLine>),
    Csv(CsvTable),
}

impl StatementFile {
    pub fn read(bytes: &[u8]) -> Result<Self, UseCaseError> {
        if bytes.len() > MAX_BYTES {
            return Err(too_large());
        }
        let text = decoded(bytes);
        let text = text.trim_start_matches('\u{feff}').trim();
        if text.is_empty() {
            return Err(without_lines());
        }
        if text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
        {
            return Err(wrong_type());
        }
        let is_marked = text.starts_with('<')
            || text
                .get(..9)
                .is_some_and(|start| start.eq_ignore_ascii_case("OFXHEADER"));
        if is_marked {
            ofx::read(text).map(Self::Ofx)
        } else {
            CsvTable::read(text).map(Self::Csv)
        }
    }
}

fn decoded(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => bytes
            .iter()
            .map(|byte| match byte {
                0x80..=0x9f => WINDOWS_1252[usize::from(byte - 0x80)],
                byte => char::from(*byte),
            })
            .collect(),
    }
}

pub fn too_large() -> UseCaseError {
    refused("O arquivo passa de 5 MB. Baixe um período menor.")
}

pub fn without_lines() -> UseCaseError {
    refused(
        "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento.",
    )
}

pub fn too_many_lines() -> UseCaseError {
    refused("O arquivo tem mais de 5.000 linhas. Baixe um período menor.")
}

pub fn wrong_type() -> UseCaseError {
    refused(
        "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.",
    )
}

pub fn unreadable() -> UseCaseError {
    refused("Não conseguimos ler este arquivo. Baixe de novo no banco ou tente o outro formato.")
}

fn refused(message: &str) -> UseCaseError {
    UseCaseError::validation("file", message)
}
