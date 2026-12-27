use std::cmp::Ordering;
use std::collections::BTreeMap;

use uuid::Uuid;

/// Two of the same state are one with the same letters and digits, whatever the case and the zeros on the left: the rule
/// of the check of the CRECI, in `auth`. `number` stays as it was typed, to be shown.
#[derive(Debug, Clone)]
pub struct Creci {
    state: String,
    number: String,
    compared: String,
}

impl Creci {
    /// `None` without two letters of the state, or without a digit other than the zeros on the left.
    pub fn new(state: &str, number: &str) -> Option<Self> {
        let state = state.trim().to_uppercase();
        let kept: String = number.chars().filter(|one| one.is_alphanumeric()).collect();
        let compared = kept.trim_start_matches('0').to_uppercase();
        let is_state = state.len() == 2 && state.chars().all(|one| one.is_ascii_uppercase());
        let is_number = compared.chars().any(|one| one.is_ascii_digit());
        (is_state && is_number).then(|| Self {
            state,
            number: number.trim().into(),
            compared,
        })
    }

    /// Of a profile. The screens write the J after the number of a company: it is found with it, however the profile has
    /// it, and `number` never has it twice.
    pub fn of_broker(state: &str, number: &str, is_company: bool) -> Option<Self> {
        if !is_company {
            return Self::new(state, number);
        }
        let number = number.trim().trim_end_matches(['J', 'j']);
        let number = number.trim_end_matches(|one: char| !one.is_alphanumeric());
        let compared = Self::new(state, &format!("{number}J"))?;
        Some(Self {
            number: number.into(),
            ..compared
        })
    }

    /// As in `CATALOGUE_WORKSPACES`: `GO-12345`. Any other sign in it is a typing mistake.
    pub fn parse(value: &str) -> Option<Self> {
        let (state, number) = value.split_once('-')?;
        let is_known =
            |one: char| one.is_ascii_alphanumeric() || one.is_whitespace() || "-.".contains(one);
        Self::new(state, number).filter(|_| number.chars().all(is_known))
    }

    pub fn state(&self) -> &str {
        &self.state
    }

    /// As it was typed.
    pub fn number(&self) -> &str {
        &self.number
    }
}

impl PartialEq for Creci {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Creci {}

impl PartialOrd for Creci {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Creci {
    fn cmp(&self, other: &Self) -> Ordering {
        (&self.state, &self.compared).cmp(&(&other.state, &other.compared))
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
    fn a_company_is_found_with_its_letter_however_the_profile_has_it() {
        for number in ["12345", "12345-J", "12345J", " 12.345-j "] {
            let company = Creci::of_broker("GO", number, true).unwrap();
            assert_eq!(Some(&company), Creci::parse("GO-12345-J").as_ref());
            assert_ne!(Some(&company), Creci::parse("GO-12345").as_ref());
            assert_eq!(company.number().replace('.', ""), "12345");
        }
        let person = Creci::of_broker("GO", "12345", false);
        assert_eq!(person, Creci::parse("GO-12345"));
        assert_eq!(Creci::of_broker("GO", "J", true), None);
    }

    #[test]
    fn a_creci_is_the_same_however_it_is_typed() {
        let creci = Creci::parse("GO-12345").unwrap();
        assert_eq!((creci.state(), creci.number()), ("GO", "12345"));
        for (state, number) in [
            ("go", "12.345"),
            (" GO ", "12 345"),
            ("Go", "012345 "),
            ("GO", "12-345"),
        ] {
            let same = Creci::new(state, number).unwrap();
            assert_eq!(same, creci);
            assert_eq!(same.number(), number.trim());
        }
        assert_eq!(Creci::parse("GO-12345-j"), Creci::new("GO", "12345J"));
        assert_ne!(Creci::parse("SP-12345").unwrap(), creci);
        assert_ne!(Creci::parse("GO-12345-J").unwrap(), creci);
        for wrong in [
            "",
            "GO",
            "GO-",
            "GO-J",
            "GO-00000",
            "-12345",
            "GOI-12345",
            "GO-12*",
            "12345-GO",
        ] {
            assert_eq!(Creci::parse(wrong), None, "{wrong}");
        }
    }
}
