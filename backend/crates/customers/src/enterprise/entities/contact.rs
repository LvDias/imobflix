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

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn filled_from(&self, other: &Self) -> Self {
        let (own, new) = (self.lines(), other.lines());
        if !own.iter().zip(new).all(|(own, new)| agree(own, new)) {
            return self.clone();
        }
        let [zip_code, street, number, complement, district, city, state] =
            std::array::from_fn(|line| own[line].clone().or_else(|| new[line].clone()));
        Self {
            zip_code,
            street,
            number,
            complement,
            district,
            city,
            state,
        }
    }

    fn lines(&self) -> [&Option<String>; 7] {
        [
            &self.zip_code,
            &self.street,
            &self.number,
            &self.complement,
            &self.district,
            &self.city,
            &self.state,
        ]
    }
}

fn agree<T: PartialEq>(own: &Option<T>, other: &Option<T>) -> bool {
    own.is_none() || other.is_none() || own == other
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

    fn filled_from(&self, other: &Self) -> Self {
        let (own_rg, own_issuer) = (&self.rg, &self.rg_issuer);
        let same_rg = agree(own_rg, &other.rg) && agree(own_issuer, &other.rg_issuer);
        let (rg, rg_issuer) = if same_rg {
            (
                own_rg.clone().or_else(|| other.rg.clone()),
                own_issuer.clone().or_else(|| other.rg_issuer.clone()),
            )
        } else {
            (own_rg.clone(), own_issuer.clone())
        };
        Self {
            email: self.email.clone().or_else(|| other.email.clone()),
            document: self.document.clone().or_else(|| other.document.clone()),
            rg,
            rg_issuer,
            birth_date: self.birth_date.or(other.birth_date),
            marital_status: self.marital_status.or(other.marital_status),
            profession: self.profession.clone().or_else(|| other.profession.clone()),
            address: self.address.filled_from(&other.address),
            profiles: if self.profiles.is_empty() {
                other.profiles.clone()
            } else {
                self.profiles.clone()
            },
            notes: self.notes.clone().or_else(|| other.notes.clone()),
            source: self.source.or(other.source),
            external_reference: self
                .external_reference
                .clone()
                .or_else(|| other.external_reference.clone()),
            ..self.clone()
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

    pub fn agrees_on_document(&self, other: &Contact) -> bool {
        agree(&self.data.document, &other.data.document)
    }

    pub fn agrees_on_rg(&self, other: &Contact) -> bool {
        agree(&self.data.rg, &other.data.rg)
    }

    pub fn merged_with(&self, removed: &Contact) -> Result<Self, UseCaseError> {
        if !self.agrees_on_document(removed) {
            return Err(UseCaseError::validation(
                "document",
                "Os documentos são diferentes, então parecem ser pessoas diferentes. \
                 Se um deles estiver errado, corrija antes de unir.",
            ));
        }
        Ok(Self {
            data: self.data.filled_from(&removed.data),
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

    #[test]
    fn a_merge_fills_only_what_is_empty_and_never_mixes_two_addresses() {
        let full = |data| Contact::new(Uuid::now_v7(), data, NOW).unwrap();
        let other = full(crate::test_support::full_contact_data());
        let bare = full(data());

        let filled = bare.merged_with(&other).unwrap();
        assert_eq!((filled.id(), filled.version()), (bare.id(), 2));
        let expected = ContactData {
            name: "Ana Inventada".into(),
            first_contact_on: bare.data().first_contact_on,
            ..other.data().clone()
        };
        assert!(*filled.data() == expected);

        let line = |value: &str| Some(value.to_string());
        let elsewhere = full(ContactData {
            rg_issuer: line("SSP/SP"),
            notes: line("Minha nota"),
            address: Address {
                city: line("Anápolis"),
                ..Address::default()
            },
            ..data()
        });
        let kept = elsewhere.merged_with(&other).unwrap();
        assert!(kept.data().address == elsewhere.data().address);
        assert!(kept.data().rg.is_none());
        assert_eq!(kept.data().notes, line("Minha nota"));

        let near = full(ContactData {
            address: Address {
                city: line("Goiânia"),
                ..Address::default()
            },
            ..data()
        });
        let near = near.merged_with(&other).unwrap();
        assert!(near.data().address == other.data().address);
    }

    #[test]
    fn two_different_documents_are_two_people() {
        use shared_kernel::DocumentType;
        let with = |number| {
            let document = Document::parse(DocumentType::Cpf, number).unwrap();
            let data = ContactData {
                document: Some(document),
                ..data()
            };
            Contact::new(Uuid::now_v7(), data, NOW).unwrap()
        };
        let [ana, bia] = ["52998224725", "11144477735"].map(with);
        assert!(ana.merged_with(&with("52998224725")).is_ok());
        assert!(matches!(
            ana.merged_with(&bia),
            Err(UseCaseError::Validation { field: Some(field), .. }) if field == "document"
        ));
    }
}
