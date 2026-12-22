use uuid::Uuid;

use super::{BankDetails, Contact, Creci, Identification, Presentation, ServiceArea, StepData};
use crate::enterprise::value_objects::{
    CreciStatus, CreciType, Document, DocumentType, ProfileFile, ProfileStep, PublishingItem,
    StepStatus,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub workspace_id: Uuid,
    pub key: String,
}

#[derive(Clone)]
pub struct Registration {
    pub name: String,
    pub holder_document: Option<Document>,
}

#[derive(Clone, Default)]
pub struct ProfileData {
    pub identification: Identification,
    pub creci: Creci,
    pub contact: Contact,
    pub service_area: ServiceArea,
    pub presentation: Presentation,
    pub bank_details: BankDetails,
    pub photo: Option<StoredFile>,
    pub creci_card: Option<StoredFile>,
    pub versions: [i32; ProfileStep::ALL.len()],
}

#[derive(Clone)]
pub struct Profile {
    user_id: Uuid,
    data: ProfileData,
}

impl Profile {
    pub fn restore(user_id: Uuid, registration: Registration, mut data: ProfileData) -> Self {
        if data.versions[ProfileStep::Identification as usize] == 0 {
            data.identification = Identification {
                full_name: Some(registration.name),
                professional_name: None,
                document: registration
                    .holder_document
                    .filter(|document| document.document_type() == DocumentType::Cpf),
            };
        }
        Self { user_id, data }
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn identification(&self) -> &Identification {
        &self.data.identification
    }

    pub fn creci(&self) -> &Creci {
        &self.data.creci
    }

    pub fn contact(&self) -> &Contact {
        &self.data.contact
    }

    pub fn service_area(&self) -> &ServiceArea {
        &self.data.service_area
    }

    pub fn presentation(&self) -> &Presentation {
        &self.data.presentation
    }

    pub fn bank_details(&self) -> &BankDetails {
        &self.data.bank_details
    }

    pub fn file(&self, file: ProfileFile) -> Option<&StoredFile> {
        match file {
            ProfileFile::Photo => self.data.photo.as_ref(),
            ProfileFile::CreciCard => self.data.creci_card.as_ref(),
        }
    }

    pub fn version(&self, step: ProfileStep) -> i32 {
        self.data.versions[step as usize]
    }

    pub fn step_data(&self, step: ProfileStep) -> StepData {
        let data = self.data.clone();
        match step {
            ProfileStep::Identification => StepData::Identification(data.identification),
            ProfileStep::Creci => StepData::Creci(data.creci),
            ProfileStep::Contact => StepData::Contact(data.contact),
            ProfileStep::ServiceArea => StepData::ServiceArea(data.service_area),
            ProfileStep::Presentation => StepData::Presentation(data.presentation),
            ProfileStep::BankDetails => StepData::BankDetails(data.bank_details),
        }
    }

    pub fn missing_publishing_items(&self) -> Vec<PublishingItem> {
        PublishingItem::ALL
            .iter()
            .copied()
            .filter(|item| !self.has(*item))
            .collect()
    }

    fn has(&self, item: PublishingItem) -> bool {
        match item {
            PublishingItem::Document => self.data.identification.document.is_some(),
            PublishingItem::Creci => {
                let creci = &self.data.creci;
                creci.number.is_some()
                    && creci.state.is_some()
                    && creci.status == Some(CreciStatus::Active)
                    && matches!(
                        creci.creci_type,
                        Some(CreciType::Individual | CreciType::Company | CreciType::Secondary)
                    )
            }
            PublishingItem::Photo => self.data.photo.is_some(),
            PublishingItem::Address => {
                let contact = &self.data.contact;
                [
                    &contact.zip_code,
                    &contact.street,
                    &contact.number,
                    &contact.district,
                    &contact.city,
                    &contact.state,
                ]
                .iter()
                .all(|field| field.is_some())
            }
            PublishingItem::ServiceArea => !self.data.service_area.cities.is_empty(),
        }
    }

    pub fn step_status(&self, step: ProfileStep) -> StepStatus {
        let data = &self.data;
        let (file, complete) = match step {
            ProfileStep::Identification => (
                data.photo.is_some(),
                data.identification.full_name.is_some()
                    && data.identification.professional_name.is_some()
                    && self.has(PublishingItem::Document)
                    && self.has(PublishingItem::Photo),
            ),
            ProfileStep::Creci => (
                data.creci_card.is_some(),
                self.has(PublishingItem::Creci) && data.creci_card.is_some(),
            ),
            ProfileStep::Contact => (false, self.has(PublishingItem::Address)),
            ProfileStep::ServiceArea => (
                false,
                self.has(PublishingItem::ServiceArea) && !data.service_area.specialties.is_empty(),
            ),
            ProfileStep::Presentation => (
                false,
                data.presentation.presentation.is_some()
                    && !data.presentation.languages.is_empty()
                    && data.presentation.experience.is_some(),
            ),
            ProfileStep::BankDetails => {
                let bank = &data.bank_details;
                let account = bank.bank_name.is_some()
                    && bank.branch.is_some()
                    && bank.account.is_some()
                    && bank.account_type.is_some();
                (false, account || bank.pix_key.is_some())
            }
        };
        if self.version(step) == 0 && !file {
            StepStatus::NotStarted
        } else if complete {
            StepStatus::Complete
        } else {
            StepStatus::Incomplete
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(document_type: DocumentType, number: &str) -> Registration {
        Registration {
            name: "Ana Inventada".into(),
            holder_document: Some(Document::parse(document_type, number).unwrap()),
        }
    }

    fn profile(data: ProfileData) -> Profile {
        Profile::restore(
            Uuid::now_v7(),
            Registration {
                name: "Ana Inventada".into(),
                holder_document: None,
            },
            data,
        )
    }

    fn file() -> Option<StoredFile> {
        Some(StoredFile {
            workspace_id: Uuid::now_v7(),
            key: "a.jpg".into(),
        })
    }

    fn text(value: &str) -> Option<String> {
        Some(value.into())
    }

    fn creci(creci_type: Option<CreciType>, status: Option<CreciStatus>) -> Creci {
        Creci {
            number: text("E-123"),
            state: text("GO"),
            creci_type,
            status,
            ..Creci::default()
        }
    }

    fn complete() -> ProfileData {
        ProfileData {
            identification: Identification {
                full_name: text("Ana Inventada"),
                professional_name: text("Ana"),
                document: Some(Document::parse(DocumentType::Cpf, "52998224725").unwrap()),
            },
            creci: creci(Some(CreciType::Individual), Some(CreciStatus::Active)),
            contact: Contact {
                zip_code: text("74000000"),
                street: text("Rua Inventada"),
                number: text("S/N"),
                district: text("Centro"),
                city: text("Goiânia"),
                state: text("GO"),
                ..Contact::default()
            },
            service_area: ServiceArea {
                cities: vec!["Goiânia".into()],
                ..ServiceArea::default()
            },
            photo: file(),
            versions: [1; 6],
            ..ProfileData::default()
        }
    }

    #[test]
    fn a_new_profile_starts_with_the_name_and_the_holder_cpf_but_never_a_cnpj() {
        let started =
            |registration| Profile::restore(Uuid::now_v7(), registration, ProfileData::default());
        let with_cpf = started(registration(DocumentType::Cpf, "52998224725"));
        assert_eq!(with_cpf.identification().full_name, text("Ana Inventada"));
        assert!(with_cpf.identification().document.is_some());
        assert!(
            !with_cpf
                .missing_publishing_items()
                .contains(&PublishingItem::Document)
        );
        let with_cnpj = started(registration(DocumentType::Cnpj, "62658737000153"));
        assert!(with_cnpj.identification().document.is_none());
        for step in ProfileStep::ALL {
            assert_eq!(with_cpf.step_status(*step), StepStatus::NotStarted);
        }
    }

    #[test]
    fn after_the_first_save_the_holder_cpf_does_not_come_back() {
        let mut data = ProfileData::default();
        data.versions[ProfileStep::Identification as usize] = 1;
        let saved = Profile::restore(
            Uuid::now_v7(),
            registration(DocumentType::Cpf, "52998224725"),
            data,
        );
        assert!(saved.identification().document.is_none());
        assert!(saved.identification().full_name.is_none());
    }

    #[test]
    fn only_an_active_creci_that_is_not_an_intern_one_counts_to_publish() {
        for creci_type in CreciType::ALL {
            for status in CreciStatus::ALL {
                let profile = profile(ProfileData {
                    creci: creci(Some(*creci_type), Some(*status)),
                    ..complete()
                });
                let counts = *status == CreciStatus::Active && *creci_type != CreciType::Intern;
                assert_eq!(
                    profile.missing_publishing_items(),
                    if counts {
                        vec![]
                    } else {
                        vec![PublishingItem::Creci]
                    },
                    "{creci_type:?} {status:?}"
                );
            }
        }
        let active = Some(CreciStatus::Active);
        let individual = Some(CreciType::Individual);
        for incomplete in [
            creci(None, active),
            creci(individual, None),
            Creci {
                number: None,
                ..creci(individual, active)
            },
            Creci {
                state: None,
                ..creci(individual, active)
            },
        ] {
            let profile = profile(ProfileData {
                creci: incomplete,
                ..complete()
            });
            assert_eq!(profile.missing_publishing_items(), [PublishingItem::Creci]);
        }
    }

    #[test]
    fn each_of_the_five_items_is_reported_when_missing() {
        assert_eq!(
            profile(ProfileData::default()).missing_publishing_items(),
            PublishingItem::ALL
        );
        assert!(profile(complete()).missing_publishing_items().is_empty());
        for (data, item) in [
            (
                ProfileData {
                    identification: Identification::default(),
                    ..complete()
                },
                PublishingItem::Document,
            ),
            (
                ProfileData {
                    photo: None,
                    ..complete()
                },
                PublishingItem::Photo,
            ),
            (
                ProfileData {
                    contact: Contact {
                        district: None,
                        ..complete().contact
                    },
                    ..complete()
                },
                PublishingItem::Address,
            ),
            (
                ProfileData {
                    service_area: ServiceArea::default(),
                    ..complete()
                },
                PublishingItem::ServiceArea,
            ),
        ] {
            assert_eq!(profile(data).missing_publishing_items(), [item]);
        }
    }

    #[test]
    fn steps_go_from_not_started_to_incomplete_to_complete() {
        use ProfileStep::{BankDetails as Bank, Contact, Creci, Identification, ServiceArea};
        use StepStatus::{Complete, Incomplete, NotStarted};

        let only_photo = profile(ProfileData {
            photo: file(),
            ..ProfileData::default()
        });
        assert_eq!(only_photo.step_status(Identification), Incomplete);
        assert_eq!(only_photo.step_status(Creci), NotStarted);

        let filled = profile(complete());
        assert_eq!(filled.step_status(Identification), Complete);
        assert_eq!(filled.step_status(Contact), Complete);
        assert_eq!(filled.step_status(Creci), Incomplete);
        assert_eq!(filled.step_status(ServiceArea), Incomplete);
        assert_eq!(filled.step_status(ProfileStep::Presentation), Incomplete);
        assert_eq!(filled.step_status(Bank), Incomplete);

        let with_card = profile(ProfileData {
            creci_card: file(),
            ..complete()
        });
        assert_eq!(with_card.step_status(Creci), Complete);
    }
}
