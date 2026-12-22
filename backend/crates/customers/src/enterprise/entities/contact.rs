use std::fmt;

use shared_kernel::{Document, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::value_objects::text::{self, LONG, SHORT};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, LegalBasis, MaritalStatus, Rg, WhatsApp,
};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Address {
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
}

impl Address {
    pub fn is_complete(&self) -> bool {
        [
            &self.zip_code,
            &self.street,
            &self.number,
            &self.district,
            &self.city,
            &self.state,
        ]
        .into_iter()
        .all(Option::is_some)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ContactData {
    pub contact_type: ContactType,
    pub name: String,
    pub whatsapp: WhatsApp,
    pub email: Option<Email>,
    pub document: Option<Document>,
    pub rg: Option<Rg>,
    pub rg_issuer: Option<String>,
    pub birth_date: Option<Date>,
    pub marital_status: Option<MaritalStatus>,
    pub profession: Option<String>,
    pub address: Address,
    pub profiles: Vec<ContactProfile>,
    pub notes: Option<String>,
    pub first_contact_on: Date,
    pub source: Option<LeadSource>,
    pub legal_basis: LegalBasis,
    pub external_reference: Option<String>,
}

impl ContactData {
    pub fn named(name: String, whatsapp: WhatsApp, now: OffsetDateTime) -> Self {
        Self {
            contact_type: ContactType::Person,
            name,
            whatsapp,
            email: None,
            document: None,
            rg: None,
            rg_issuer: None,
            birth_date: None,
            marital_status: None,
            profession: None,
            address: Address::default(),
            profiles: Vec::new(),
            notes: None,
            first_contact_on: clock::business_date(now),
            source: None,
            legal_basis: LegalBasis::PreContract,
            external_reference: None,
        }
    }

    fn validated(self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        if self
            .birth_date
            .is_some_and(|date| date > clock::business_date(now))
        {
            return Err(UseCaseError::validation(
                "birth_date",
                "Informe uma data que já passou.",
            ));
        }
        let address = Address {
            zip_code: text::zip_code(self.address.zip_code)?,
            street: text::line("street", self.address.street, SHORT)?,
            number: text::line("number", self.address.number, SHORT)?,
            complement: text::line("complement", self.address.complement, SHORT)?,
            district: text::line("district", self.address.district, SHORT)?,
            city: text::line("city", self.address.city, SHORT)?,
            state: text::state(self.address.state)?,
        };
        Ok(Self {
            name: text::required("name", self.name, SHORT, "Informe o nome.")?,
            rg_issuer: text::line("rg_issuer", self.rg_issuer, SHORT)?,
            profession: text::line("profession", self.profession, SHORT)?,
            notes: text::paragraph("notes", self.notes, LONG)?,
            external_reference: text::line("external_reference", self.external_reference, SHORT)?,
            profiles: ContactProfile::ALL
                .iter()
                .copied()
                .filter(|profile| self.profiles.contains(profile))
                .collect(),
            address,
            ..self
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Contact {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    data: ContactData,
}

impl Contact {
    pub fn new(
        workspace_id: Uuid,
        data: ContactData,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            version: 1,
            data: data.validated(now)?,
        })
    }

    pub fn restore(id: Uuid, workspace_id: Uuid, version: i64, data: ContactData) -> Self {
        Self {
            id,
            workspace_id,
            version,
            data,
        }
    }

    pub fn updated(&self, data: ContactData, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        Ok(Self {
            data: data.validated(now)?,
            version: self.version + 1,
            ..self.clone()
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn data(&self) -> &ContactData {
        &self.data
    }
}

impl fmt::Debug for Contact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Contact({}, ..)", self.id)
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::{date, datetime};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-22 01:00 UTC);

    fn data() -> ContactData {
        ContactData::named(
            " Ana Inventada ".into(),
            WhatsApp::parse("62900000001").unwrap(),
            NOW,
        )
    }

    #[test]
    fn a_name_and_a_whatsapp_are_enough() {
        let contact = Contact::new(Uuid::now_v7(), data(), NOW).unwrap();

        assert_eq!(contact.version(), 1);
        assert_eq!(contact.data().name, "Ana Inventada");
        assert_eq!(contact.data().whatsapp.as_e164(), "+5562900000001");
        assert_eq!(contact.data().contact_type, ContactType::Person);
        assert_eq!(contact.data().first_contact_on, date!(2026 - 12 - 21));
        assert_eq!(contact.data().legal_basis, LegalBasis::PreContract);
        assert_eq!(contact.data().source, None);
        assert!(!format!("{contact:?}").contains("Ana"));
    }

    #[test]
    fn invalid_fields_return_422_on_their_name() {
        let long = || Some("a".repeat(SHORT + 1));
        let today = date!(2026 - 12 - 21);
        let with = |change: fn(&mut Address, Option<String>)| {
            let mut data = data();
            change(&mut data.address, long());
            data
        };
        for (field, data) in [
            (
                "name",
                ContactData {
                    name: "  ".into(),
                    ..data()
                },
            ),
            (
                "birth_date",
                ContactData {
                    birth_date: Some(today + Duration::DAY),
                    ..data()
                },
            ),
            (
                "rg_issuer",
                ContactData {
                    rg_issuer: long(),
                    ..data()
                },
            ),
            (
                "profession",
                ContactData {
                    profession: long(),
                    ..data()
                },
            ),
            (
                "notes",
                ContactData {
                    notes: Some("a".repeat(LONG + 1)),
                    ..data()
                },
            ),
            ("zip_code", with(|address, value| address.zip_code = value)),
            ("street", with(|address, value| address.street = value)),
            ("number", with(|address, value| address.number = value)),
            (
                "complement",
                with(|address, value| address.complement = value),
            ),
            ("district", with(|address, value| address.district = value)),
            ("city", with(|address, value| address.city = value)),
            ("state", with(|address, value| address.state = value)),
        ] {
            let error = Contact::new(Uuid::now_v7(), data, NOW).unwrap_err();
            assert_eq!(error.status().as_u16(), 422, "{field}");
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        let born_today = ContactData {
            birth_date: Some(today),
            ..data()
        };
        assert!(Contact::new(Uuid::now_v7(), born_today, NOW).is_ok());
    }

    #[test]
    fn an_update_keeps_the_identity_and_moves_the_version() {
        let contact = Contact::new(Uuid::now_v7(), data(), NOW).unwrap();
        let profiles = vec![
            ContactProfile::Seller,
            ContactProfile::Buyer,
            ContactProfile::Seller,
        ];

        let updated = contact
            .updated(ContactData { profiles, ..data() }, NOW)
            .unwrap();

        assert_eq!(updated.id(), contact.id());
        assert_eq!(updated.workspace_id(), contact.workspace_id());
        assert_eq!(updated.version(), 2);
        assert_eq!(
            updated.data().profiles,
            [ContactProfile::Buyer, ContactProfile::Seller]
        );
    }
}
