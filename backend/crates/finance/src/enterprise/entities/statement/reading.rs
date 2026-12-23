use time::{Date, Month as CalendarMonth};

use crate::enterprise::value_objects::{Amount, Month};

const SHOWN_MAX: usize = 40;

pub fn clean(text: &str, max: usize) -> String {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let clipped: String = words.join(" ").chars().take(max).collect();
    clipped.trim_end().to_string()
}

pub fn date(text: &str) -> Result<Date, String> {
    let text = text.trim();
    let parts: Vec<&str> = text.split(['/', '-']).collect();
    let date = match parts[..] {
        [day, month, year] if text.matches('/').count() == 2 => calendar(year, month, day),
        [year, month, day] if text.matches('-').count() == 2 => calendar(year, month, day),
        _ => None,
    };
    date.ok_or_else(|| invalid_date(text))
}

pub fn ofx_date(text: &str) -> Result<Date, String> {
    let text = text.trim();
    text.get(..8)
        .filter(|day| day.is_ascii())
        .and_then(|day| calendar(&day[..4], &day[4..6], &day[6..]))
        .ok_or_else(|| invalid_date(text))
}

fn invalid_date(text: &str) -> String {
    if text.is_empty() {
        "Sem data".into()
    } else {
        format!("Data inválida: {}", clean(text, SHOWN_MAX))
    }
}

fn calendar(year: &str, month: &str, day: &str) -> Option<Date> {
    let digits = |text: &str, length: usize| -> Option<u16> {
        (text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let year = i32::from(digits(year, 4)?);
    let month = CalendarMonth::try_from(u8::try_from(digits(month, 2)?).ok()?).ok()?;
    let day = u8::try_from(digits(day, 2)?).ok()?;
    Date::from_calendar_date(year, month, day)
        .ok()
        .filter(|date| Month::YEARS.contains(&date.year()))
}

enum Unread {
    TwoReadings,
    Invalid,
}

pub fn cents(text: &str) -> Result<i64, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err("Sem valor".into());
    }
    let (is_negative, digits) = match compact.strip_prefix("R$") {
        Some(rest) => without_sign(rest),
        None => {
            let (is_negative, rest) = without_sign(&compact);
            (is_negative, rest.strip_prefix("R$").unwrap_or(rest))
        }
    };
    let shown = || clean(text, SHOWN_MAX);
    let cents = magnitude(digits).map_err(|unread| match unread {
        Unread::TwoReadings => format!("Valor com duas leituras: {}", shown()),
        Unread::Invalid => format!("Valor inválido: {}", shown()),
    })?;
    if cents > Amount::MAX_CENTS {
        return Err("Valor acima do limite".into());
    }
    Ok(if is_negative { -cents } else { cents })
}

fn without_sign(text: &str) -> (bool, &str) {
    match text.strip_prefix(['-', '\u{2212}']) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    }
}

fn magnitude(text: &str) -> Result<i64, Unread> {
    let Some(position) = text.rfind(['.', ',']) else {
        return to_cents(text, "");
    };
    let (head, tail) = (&text[..position], &text[position + 1..]);
    let (mark, other) = if text[position..].starts_with('.') {
        ('.', ',')
    } else {
        (',', '.')
    };
    if head.contains(mark) {
        return to_cents(&ungrouped(text, mark)?, "");
    }
    if head.contains(other) {
        return to_cents(&ungrouped(head, other)?, decimals(tail)?);
    }
    if tail.len() == 3 && (1..=3).contains(&head.len()) && !head.starts_with('0') {
        return Err(Unread::TwoReadings);
    }
    to_cents(head, decimals(tail)?)
}

fn decimals(tail: &str) -> Result<&str, Unread> {
    if (1..=2).contains(&tail.len()) {
        Ok(tail)
    } else {
        Err(Unread::Invalid)
    }
}

fn ungrouped(text: &str, mark: char) -> Result<String, Unread> {
    let groups: Vec<&str> = text.split(mark).collect();
    let is_grouped = groups.iter().enumerate().all(|(index, group)| {
        if index == 0 {
            (1..=3).contains(&group.len())
        } else {
            group.len() == 3
        }
    });
    if is_grouped {
        Ok(groups.concat())
    } else {
        Err(Unread::Invalid)
    }
}

fn to_cents(whole: &str, decimals: &str) -> Result<i64, Unread> {
    let digits = format!("{whole}{decimals:0<2}");
    if whole.len() + decimals.len() == 0 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Unread::Invalid);
    }
    digits.parse().map_err(|_| Unread::Invalid)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn reads_the_two_ways_of_writing_an_amount() {
        for (text, expected) in [
            ("1.234,56", 123_456),
            ("1234.56", 123_456),
            ("1,234.56", 123_456),
            ("1234,56", 123_456),
            ("-1.234.567,89", -123_456_789),
            ("1.234.567", 123_456_700),
            ("1234", 123_400),
            ("+10,5", 1_050),
            (",50", 50),
            ("R$ 1.500,00", 150_000),
            ("-R$ 10,00", -1_000),
            ("R$ -10,00", -1_000),
            ("\u{2212}3,00", -300),
            ("0,00", 0),
            ("999.999.999,99", Amount::MAX_CENTS),
        ] {
            assert_eq!(cents(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn an_amount_with_two_readings_is_never_guessed() {
        for text in ["1.234", "-1,234", "R$ 123.456"] {
            let reason = cents(text).unwrap_err();
            assert_eq!(reason, format!("Valor com duas leituras: {text}"));
        }
    }

    #[test]
    fn refuses_what_is_not_an_amount() {
        for text in [
            "abc",
            "--5",
            "1.23.456",
            "1.234,567",
            "0.123",
            "1234.567",
            "1,",
            ".",
            "-",
            "R$",
            "1e5",
            "15R$0",
            "10,0a",
            "1.234.56",
            "12,34,56",
            "٣",
        ] {
            let reason = cents(text).unwrap_err();
            assert_eq!(reason, format!("Valor inválido: {text}"));
        }
        assert_eq!(cents(" "), Err("Sem valor".into()));
        assert_eq!(
            cents("1.000.000.000,00"),
            Err("Valor acima do limite".into())
        );
        let endless = "9".repeat(5_000);
        assert!(cents(&endless).unwrap_err().chars().count() < 80);
    }

    #[test]
    fn reads_the_two_ways_of_writing_a_date_and_refuses_the_others() {
        for text in ["22/12/2026", "2026-12-22", " 22/12/2026 "] {
            assert_eq!(date(text), Ok(date!(2026 - 12 - 22)), "{text}");
        }
        for text in [
            "31/02/2026",
            "22/12/26",
            "2026/12/22",
            "22-12-2026",
            "22/12-2026",
            "1/2/2026",
            "01/01/0001",
            "+1/01/2026",
            "ontem",
        ] {
            assert_eq!(date(text), Err(format!("Data inválida: {text}")));
        }
        assert_eq!(date(""), Err("Sem data".into()));
    }

    #[test]
    fn the_day_of_an_ofx_file_is_the_one_written_in_it() {
        for text in [
            "20261222",
            "20261222235959[-3:BRT]",
            "20261222000000.000[0:GMT]",
        ] {
            assert_eq!(ofx_date(text), Ok(date!(2026 - 12 - 22)), "{text}");
        }
        for text in ["20260231", "2026", "2026122é", "22/12/2026"] {
            assert!(ofx_date(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_text_loses_control_characters_repeated_spaces_and_what_is_too_long() {
        assert_eq!(clean("  Pix\u{0} \t recebido\n", 200), "Pix recebido");
        assert_eq!(clean("água fria", 5), "água");
    }
}
