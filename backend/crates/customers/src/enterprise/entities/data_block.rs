use serde_json::{Value, json};
use shared_kernel::{Document, DocumentType};
use time::Date;
use time::macros::format_description;

use super::{Address, ContactData};
use crate::enterprise::value_objects::{MaritalStatus, Rg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataBlock {
    Document,
    Rg,
    Address,
    BirthDate,
    MaritalStatus,
    Profession,
}

impl DataBlock {
    pub const ALL: [Self; 6] = [
        Self::Document,
        Self::Rg,
        Self::Address,
        Self::BirthDate,
        Self::MaritalStatus,
        Self::Profession,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Rg => "rg",
            Self::Address => "address",
            Self::BirthDate => "birth_date",
            Self::MaritalStatus => "marital_status",
            Self::Profession => "profession",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|block| block.as_str() == value)
    }

    pub fn value_in(self, data: &ContactData) -> Option<Value> {
        match self {
            Self::Document => data.document.as_ref().map(|document| {
                json!({ "type": document.document_type().as_str(), "number": document.number() })
            }),
            Self::Rg => (data.rg.is_some() || data.rg_issuer.is_some()).then(|| {
                json!({
                    "number": data.rg.as_ref().map(|rg| rg.number()),
                    "issuer": data.rg_issuer,
                })
            }),
            Self::Address => (!data.address.is_empty()).then(|| {
                let address = &data.address;
                json!({
                    "zip_code": address.zip_code,
                    "street": address.street,
                    "number": address.number,
                    "complement": address.complement,
                    "district": address.district,
                    "city": address.city,
                    "state": address.state,
                })
            }),
            Self::BirthDate => data.birth_date.map(|date| json!(date.to_string())),
            Self::MaritalStatus => data.marital_status.map(|status| json!(status.as_str())),
            Self::Profession => data.profession.as_ref().map(|profession| json!(profession)),
        }
    }

    pub fn put_in(self, data: &mut ContactData, value: &Value) -> Option<()> {
        let text = |key: &str| value[key].as_str().map(str::to_string);
        match self {
            Self::Document => {
                let document_type = DocumentType::parse(value["type"].as_str()?)?;
                data.document = Some(Document::restore(document_type, text("number")?));
            }
            Self::Rg => {
                data.rg = text("number").map(Rg::restore);
                data.rg_issuer = text("issuer");
            }
            Self::Address => {
                data.address = Address {
                    zip_code: text("zip_code"),
                    street: text("street"),
                    number: text("number"),
                    complement: text("complement"),
                    district: text("district"),
                    city: text("city"),
                    state: text("state"),
                };
            }
            Self::BirthDate => {
                let format = format_description!("[year]-[month]-[day]");
                data.birth_date = Some(Date::parse(value.as_str()?, &format).ok()?);
            }
            Self::MaritalStatus => {
                data.marital_status = Some(MaritalStatus::parse(value.as_str()?)?);
            }
            Self::Profession => data.profession = Some(value.as_str()?.to_string()),
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::WhatsApp;
    use crate::test_support::full_contact_data;

    #[test]
    fn every_block_goes_back_exactly_as_it_was() {
        let full = full_contact_data();
        let whatsapp = WhatsApp::parse("62900000002").unwrap();
        let bare = ContactData::named("Ana".into(), whatsapp, shared_kernel::clock::now());
        for block in DataBlock::ALL {
            let value = block.value_in(&full).unwrap();
            let mut restored = bare.clone();
            block.put_in(&mut restored, &value).unwrap();
            for other in DataBlock::ALL {
                let expected = if other == block {
                    Some(value.clone())
                } else {
                    None
                };
                assert_eq!(other.value_in(&restored), expected);
            }
        }
    }
}
