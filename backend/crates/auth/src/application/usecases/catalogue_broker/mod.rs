//! Criterion 1 of `docs/product/catalogue.md`, but for the block, which is of the crate `catalogue`.

use uuid::Uuid;

use crate::enterprise::entities::creci_check::{CreciCheckAnswer, comparable_number};
use crate::enterprise::entities::{MissingBrokerItem, PublicBroker, PublicCreci};
use crate::enterprise::value_objects::RateLimit;

/// Criterion 13, for each account.
pub const CRECI_SEARCHES: RateLimit = RateLimit::daily("catalogue_creci_searches", 20);
/// Of one account for one CRECI: the same one again, in the same day, is not another search.
pub const CRECI_SEARCHED: RateLimit = RateLimit::daily("catalogue_creci_searched", 1);

/// An account of the list, with the CRECI that our team looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedBroker {
    pub workspace_id: Uuid,
    pub creci_state: String,
    pub creci_number: String,
}

/// All that another account may read of a broker (criterion 8). The id is only for the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueBroker {
    pub workspace_id: Uuid,
    pub professional_name: String,
    pub creci: PublicCreci,
    pub cities: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingCatalogueItem {
    Profile(MissingBrokerItem),
    /// The CRECI of the profile is not the one that our team looked at.
    ListedCreci,
    /// Barred by our team, or changed after the check: out also of a list written by hand, and with the review off.
    CreciCheck,
}

fn is_the_same(creci: &PublicCreci, state: &str, number: &str) -> bool {
    let number = comparable_number(number);
    let mut shown = comparable_number(&creci.number);
    // The screens write it after the number of a company, whose profile may not have it.
    if creci.is_company && !shown.is_empty() && !shown.ends_with('J') {
        shown.push('J');
    }
    !number.is_empty() && creci.state.trim().eq_ignore_ascii_case(state.trim()) && shown == number
}

pub fn missing(listed: &ListedBroker, broker: &PublicBroker) -> Vec<MissingCatalogueItem> {
    let is_another = broker
        .creci
        .as_ref()
        .is_some_and(|creci| !is_the_same(creci, &listed.creci_state, &listed.creci_number));
    let is_barred = broker.creci_check == CreciCheckAnswer::Barred;
    let of_the_profile = broker.missing.iter().copied();
    of_the_profile
        .map(MissingCatalogueItem::Profile)
        .chain(is_another.then_some(MissingCatalogueItem::ListedCreci))
        .chain(is_barred.then_some(MissingCatalogueItem::CreciCheck))
        .collect()
}

/// `found` has only the accounts that are open, each with its owner.
pub fn taking_part(
    listed: &[ListedBroker],
    found: &[(Uuid, PublicBroker)],
) -> Vec<CatalogueBroker> {
    let brokers = listed.iter().filter_map(|account| {
        let (_, broker) = found.iter().find(|(id, _)| *id == account.workspace_id)?;
        if !missing(account, broker).is_empty() {
            return None;
        }
        Some(CatalogueBroker {
            workspace_id: account.workspace_id,
            professional_name: broker.professional_name.clone()?,
            creci: broker.creci.clone()?,
            cities: broker.cities.clone(),
        })
    });
    brokers.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the search of the catalogue, which looks only among who its door let in.
    fn by_creci(
        mut brokers: Vec<CatalogueBroker>,
        state: &str,
        number: &str,
    ) -> Option<CatalogueBroker> {
        brokers.retain(|broker| is_the_same(&broker.creci, state, number));
        brokers.pop().filter(|_| brokers.is_empty())
    }

    fn broker(number: &str) -> CatalogueBroker {
        CatalogueBroker {
            workspace_id: Uuid::now_v7(),
            professional_name: "Pessoa Inventada".into(),
            creci: PublicCreci {
                number: number.into(),
                state: "GO".into(),
                is_company: false,
            },
            cities: Vec::new(),
        }
    }

    #[test]
    fn a_broker_is_found_only_by_the_whole_creci_and_only_when_it_is_of_one() {
        let ana = broker("12.345-f");
        let all = [ana.clone(), broker("222"), broker("2.22")];
        for (state, number) in [
            ("GO", "12345-F"),
            (" go ", "12 345-f"),
            ("GO", "12345F"),
            ("GO", "0012.345/F"),
        ] {
            assert_eq!(by_creci(all.to_vec(), state, number), Some(ana.clone()));
        }
        for (state, number) in [
            ("SP", "12345-F"),
            ("GO", "12345"),
            ("GO", "1"),
            ("GO", ""),
            ("", "12345-F"),
            ("GO", "%"),
            ("GO", "000"),
            ("GO", "123450F"),
            ("GO", "222"),
        ] {
            assert_eq!(by_creci(all.to_vec(), state, number), None, "{number}");
        }
    }

    #[test]
    fn a_company_is_found_as_the_screens_show_it_and_never_taken_for_a_person() {
        let company = |number: &str| {
            let mut company = broker(number);
            company.creci.is_company = true;
            company
        };
        let person = broker("12345");
        for typed in ["12345", "12345-J", "12.345 j"] {
            let company = company(typed);
            let all = [person.clone(), company.clone()];
            for number in ["12345-J", "12345j"] {
                assert_eq!(by_creci(all.to_vec(), "GO", number), Some(company.clone()));
            }
            assert_eq!(by_creci(all.to_vec(), "GO", "12345"), Some(person.clone()));

            let public = PublicBroker {
                user_id: Uuid::now_v7(),
                professional_name: Some(company.professional_name.clone()),
                creci: Some(company.creci.clone()),
                presentation: None,
                cities: Vec::new(),
                neighborhoods: Vec::new(),
                specialties: Vec::new(),
                languages: Vec::new(),
                photo_key: None,
                missing: Vec::new(),
                creci_check: CreciCheckAnswer::NotChecked,
            };
            let listed = |number: &str| ListedBroker {
                workspace_id: company.workspace_id,
                creci_state: "GO".into(),
                creci_number: number.into(),
            };
            assert!(missing(&listed("12345-J"), &public).is_empty());
            let another = [MissingCatalogueItem::ListedCreci];
            assert_eq!(missing(&listed("12345"), &public), another);
        }
        assert_eq!(by_creci(vec![company("")], "GO", "J"), None);
    }
}
