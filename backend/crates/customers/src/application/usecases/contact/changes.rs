use shared_kernel::{Actor, Document, UseCaseError};
use time::Date;

use crate::enterprise::entities::{Address, ContactData};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, LegalBasis, MaritalStatus, Rg, WhatsApp,
};

type Text = Option<Option<String>>;

#[derive(Default)]
pub struct ContactChanges {
    pub contact_type: Option<ContactType>,
    pub name: Option<String>,
    pub whatsapp: Option<WhatsApp>,
    pub email: Option<Option<Email>>,
    pub document: Option<Option<Document>>,
    pub rg: Option<Option<Rg>>,
    pub rg_issuer: Text,
    pub birth_date: Option<Option<Date>>,
    pub marital_status: Option<Option<MaritalStatus>>,
    pub profession: Text,
    pub zip_code: Text,
    pub street: Text,
    pub number: Text,
    pub complement: Text,
    pub district: Text,
    pub city: Text,
    pub state: Text,
    pub profiles: Option<Vec<ContactProfile>>,
    pub notes: Text,
    pub first_contact_on: Option<Date>,
    pub source: Option<Option<LeadSource>>,
    pub legal_basis: Option<LegalBasis>,
}

impl ContactChanges {
    pub fn authorize(&self, actor: &Actor) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;
        if self.document.is_some() || self.rg.is_some() || self.rg_issuer.is_some() {
            actor.require("customer:document")?;
        }
        Ok(())
    }

    pub fn apply(self, saved: ContactData) -> Result<ContactData, UseCaseError> {
        let source = match self.source {
            Some(source) if source != saved.source => LeadSource::chosen_by_person(source)?,
            _ => saved.source,
        };
        let address = saved.address;
        Ok(ContactData {
            contact_type: self.contact_type.unwrap_or(saved.contact_type),
            name: self.name.unwrap_or(saved.name),
            whatsapp: self.whatsapp.unwrap_or(saved.whatsapp),
            email: self.email.unwrap_or(saved.email),
            document: self.document.unwrap_or(saved.document),
            rg: self.rg.unwrap_or(saved.rg),
            rg_issuer: self.rg_issuer.unwrap_or(saved.rg_issuer),
            birth_date: self.birth_date.unwrap_or(saved.birth_date),
            marital_status: self.marital_status.unwrap_or(saved.marital_status),
            profession: self.profession.unwrap_or(saved.profession),
            address: Address {
                zip_code: self.zip_code.unwrap_or(address.zip_code),
                street: self.street.unwrap_or(address.street),
                number: self.number.unwrap_or(address.number),
                complement: self.complement.unwrap_or(address.complement),
                district: self.district.unwrap_or(address.district),
                city: self.city.unwrap_or(address.city),
                state: self.state.unwrap_or(address.state),
            },
            profiles: self.profiles.unwrap_or(saved.profiles),
            notes: self.notes.unwrap_or(saved.notes),
            first_contact_on: self.first_contact_on.unwrap_or(saved.first_contact_on),
            source,
            legal_basis: self.legal_basis.unwrap_or(saved.legal_basis),
            external_reference: saved.external_reference,
        })
    }
}
