use std::fmt;

use shared_kernel::UseCaseError;

const BRAZIL: &str = "55";
const FOREIGN_CODES: &str = "1 7 20 27 30 31 32 33 34 36 39 40 41 43 44 45 46 47 48 49 51 52 53 54 56 57 58 60 61 62 \
    63 64 65 66 81 82 84 86 90 91 92 93 94 95 98 211 212 213 216 218 220 221 222 223 224 225 \
    226 227 228 229 230 231 232 233 234 235 236 237 238 239 240 241 242 243 244 245 248 249 \
    250 251 252 253 254 255 256 257 258 260 261 262 263 264 265 266 267 268 269 291 297 298 \
    299 350 351 352 353 354 355 356 357 358 359 370 371 372 373 374 375 376 377 378 380 381 \
    382 383 385 386 387 389 420 421 423 500 501 502 503 504 505 506 507 508 509 590 591 592 \
    593 594 595 596 597 598 599 670 673 674 675 676 677 678 679 680 682 685 686 687 688 689 \
    691 692 850 852 853 855 856 880 886 960 961 962 963 964 965 966 967 968 970 971 972 973 \
    974 975 976 977 992 993 994 995 996 998";

#[derive(Clone, PartialEq, Eq)]
pub struct WhatsApp(String);

impl WhatsApp {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        international_digits(value.trim())
            .filter(|digits| is_valid(digits))
            .map(|digits| Self(format!("+{digits}")))
            .ok_or_else(|| UseCaseError::validation("whatsapp", "Informe um WhatsApp válido."))
    }

    pub fn restore(e164: String) -> Self {
        Self(e164)
    }

    pub fn as_e164(&self) -> &str {
        &self.0
    }

    /// With the country code, as `wa.me` takes it.
    pub fn digits(&self) -> &str {
        self.0.trim_start_matches('+')
    }
}

impl fmt::Debug for WhatsApp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WhatsApp(..)")
    }
}

fn international_digits(value: &str) -> Option<String> {
    let (international, rest) = match value.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    if !rest
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '.' | '(' | ')'))
    {
        return None;
    }
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    match digits.len() {
        _ if international => Some(digits),
        10 | 11 => Some(format!("{BRAZIL}{digits}")),
        12 | 13 if digits.starts_with(BRAZIL) => Some(digits),
        _ => None,
    }
}

fn is_valid(digits: &str) -> bool {
    match digits.strip_prefix(BRAZIL) {
        Some(national) => is_brazilian(national.as_bytes()),
        None => {
            (8..=15).contains(&digits.len())
                && FOREIGN_CODES
                    .split_ascii_whitespace()
                    .any(|code| digits.starts_with(code))
        }
    }
}

fn is_brazilian(national: &[u8]) -> bool {
    match national {
        [b'1'..=b'9', b'1'..=b'9', subscriber @ ..] => matches!(
            (subscriber.len(), subscriber.first()),
            (9, Some(b'9')) | (8, Some(b'2'..=b'5'))
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazil_is_the_default_and_other_countries_need_their_code() {
        for (value, expected) in [
            ("62900000000", "+5562900000000"),
            (" (62) 90000-0000 ", "+5562900000000"),
            ("5562900000000", "+5562900000000"),
            ("+55 62 90000-0000", "+5562900000000"),
            ("(62) 3200-0000", "+556232000000"),
            ("55 90000-0000", "+5555900000000"),
            ("+351 912 345 678", "+351912345678"),
            ("+1 415 555 0100", "+14155550100"),
        ] {
            assert_eq!(WhatsApp::parse(value).unwrap().as_e164(), expected);
        }
    }

    #[test]
    fn anything_else_returns_422_on_whatsapp() {
        for value in [
            "",
            "+",
            "900000000",
            "62800000000",
            "6290000000",
            "20900000000",
            "+5562800000000",
            "+55629000000000",
            "351912345678",
            "+999123456789",
            "+0123456789",
            "+1415555",
            "+1415555010012345",
            "62 90000-0000 ramal 2",
            "٦٢٩٠٠٠٠٠٠٠٠",
        ] {
            let error = WhatsApp::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("whatsapp"), "{value:?}");
            assert_eq!(error.message, "Informe um WhatsApp válido.");
        }
    }

    #[test]
    fn debug_hides_the_number() {
        let whatsapp = WhatsApp::parse("62900000000").unwrap();
        assert_eq!(format!("{whatsapp:?}"), "WhatsApp(..)");
    }
}
