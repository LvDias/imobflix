use std::collections::BTreeMap;

use uuid::Uuid;

/// Compared without spaces, dots and case, so that two ways of typing a number are one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Creci {
    state: String,
    number: String,
}

impl Creci {
    /// `None` without two letters of the state or without a digit in the number.
    pub fn new(state: &str, number: &str) -> Option<Self> {
        let clean = |text: &str| -> String {
            let kept = text
                .chars()
                .filter(|one| !one.is_whitespace() && *one != '.');
            kept.collect::<String>().to_uppercase()
        };
        let (state, number) = (clean(state), clean(number));
        let is_state = state.len() == 2 && state.chars().all(|one| one.is_ascii_uppercase());
        let is_number = number.chars().any(|one| one.is_ascii_digit())
            && number
                .chars()
                .all(|one| one.is_ascii_alphanumeric() || one == '-');
        (is_state && is_number).then_some(Self { state, number })
    }

    /// As in `CATALOGUE_WORKSPACES`: `GO-00000`.
    pub fn parse(value: &str) -> Option<Self> {
        let (state, number) = value.split_once('-')?;
        Self::new(state, number)
    }

    pub fn state(&self) -> &str {
        &self.state
    }

    pub fn number(&self) -> &str {
        &self.number
    }
}

/// An account of the list, with the CRECI that our team looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedAccount {
    pub workspace_id: Uuid,
    pub creci: Creci,
}

/// The numbers of criterion 31, for each account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadingLimits {
    pub pages_per_day: u32,
    pub shown_per_day: u32,
    pub shown_per_30_days: u32,
    pub opened_per_day: u32,
    pub opened_per_30_days: u32,
}

impl Default for ReadingLimits {
    fn default() -> Self {
        Self {
            pages_per_day: 40,
            shown_per_day: 300,
            shown_per_30_days: 3_000,
            opened_per_day: 60,
            opened_per_30_days: 400,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogueSwitches {
    /// `CATALOGUE_ENABLED`. It only counts with `PROPERTIES_ENABLED`.
    pub is_enabled: bool,
    /// `CATALOGUE_WORKSPACES`. Empty: nobody takes part.
    pub accounts: BTreeMap<Uuid, Creci>,
    pub limits: ReadingLimits,
}

impl CatalogueSwitches {
    /// None while it is off.
    pub fn listed(&self) -> Vec<ListedAccount> {
        let accounts = self.accounts.iter().filter(|_| self.is_enabled);
        let accounts = accounts.map(|(workspace_id, creci)| ListedAccount {
            workspace_id: *workspace_id,
            creci: creci.clone(),
        });
        accounts.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_creci_is_the_same_however_it_is_typed() {
        let creci = Creci::parse("GO-12345").unwrap();
        assert_eq!((creci.state(), creci.number()), ("GO", "12345"));
        for (state, number) in [("go", "12.345"), (" GO ", "12 345"), ("Go", "12345 ")] {
            assert_eq!(Creci::new(state, number).as_ref(), Some(&creci));
        }
        assert_ne!(Creci::parse("SP-12345").unwrap(), creci);
        assert_ne!(Creci::parse("GO-12345-J").unwrap(), creci);
        for wrong in [
            "",
            "GO",
            "GO-",
            "GO-J",
            "-12345",
            "GOI-12345",
            "GO-12*",
            "12345-GO",
        ] {
            assert_eq!(Creci::parse(wrong), None, "{wrong}");
        }
    }
}
