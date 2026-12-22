use shared_kernel::DocumentType;

use super::Address;
use crate::enterprise::value_objects::{ContactType, MissingPartyField};

#[derive(Clone, PartialEq, Eq)]
pub struct PartyIdentity {
    pub contact_type: ContactType,
    pub document_type: Option<DocumentType>,
    pub has_rg: bool,
    pub address: Address,
}

impl PartyIdentity {
    pub fn missing_to_buy(&self) -> Vec<MissingPartyField> {
        let is_person = self.contact_type == ContactType::Person;
        let document = if is_person {
            DocumentType::Cpf
        } else {
            DocumentType::Cnpj
        };
        [
            (
                MissingPartyField::Document,
                self.document_type != Some(document),
            ),
            (MissingPartyField::Rg, is_person && !self.has_rg),
            (MissingPartyField::Address, !self.address.is_complete()),
        ]
        .into_iter()
        .filter_map(|(field, is_missing)| is_missing.then_some(field))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address() -> Address {
        let text = |value: &str| Some(value.to_string());
        Address {
            zip_code: text("74000000"),
            street: text("Rua das Flores"),
            number: text("10"),
            complement: None,
            district: text("Centro"),
            city: text("Goiânia"),
            state: text("GO"),
        }
    }

    #[test]
    fn a_person_needs_cpf_rg_and_address_and_a_company_cnpj_and_address() {
        use MissingPartyField::{Address as Place, Document, Rg};
        let person = PartyIdentity {
            contact_type: ContactType::Person,
            document_type: Some(DocumentType::Cpf),
            has_rg: true,
            address: address(),
        };
        let company = PartyIdentity {
            contact_type: ContactType::Company,
            document_type: Some(DocumentType::Cnpj),
            has_rg: false,
            address: address(),
        };
        assert_eq!(person.missing_to_buy(), []);
        assert_eq!(company.missing_to_buy(), []);
        for (identity, missing) in [
            (
                PartyIdentity {
                    document_type: None,
                    has_rg: false,
                    address: Address::default(),
                    ..person.clone()
                },
                vec![Document, Rg, Place],
            ),
            (
                PartyIdentity {
                    document_type: Some(DocumentType::Cnpj),
                    ..person.clone()
                },
                vec![Document],
            ),
            (
                PartyIdentity {
                    document_type: Some(DocumentType::Cpf),
                    ..company.clone()
                },
                vec![Document],
            ),
        ] {
            assert_eq!(identity.missing_to_buy(), missing);
        }
    }

    #[test]
    fn every_part_of_the_address_but_the_complement_is_required() {
        assert!(address().is_complete());
        let clear: [fn(&mut Address); 6] = [
            |address| address.zip_code = None,
            |address| address.street = None,
            |address| address.number = None,
            |address| address.district = None,
            |address| address.city = None,
            |address| address.state = None,
        ];
        for clear in clear {
            let mut address = address();
            clear(&mut address);
            assert!(!address.is_complete());
        }
    }
}
