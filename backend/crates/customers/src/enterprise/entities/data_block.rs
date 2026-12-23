use serde_json::{Value, json};

use super::ContactData;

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
}
