use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::UseCaseError;
use utoipa::ToSchema;

use super::creci_check::CreciCheckDto;
use crate::application::usecases::creci_check::get::CreciCheckView;
use crate::application::usecases::profile::ProfileView;
use crate::application::usecases::profile::update_step::StepChange;
use crate::enterprise::entities::{Contact, Creci, Presentation, Profile, ServiceArea, SocialLink};
use crate::enterprise::value_objects::{
    AccountType, CreciStatus, CreciType, Document, DocumentType, PixKey, ProfileFile, ProfileStep,
};

const MIN_CHARS_TO_SHOW_ENDING: usize = 6;
const ENDING_CHARS: usize = 2;

#[derive(Serialize, ToSchema)]
pub struct ProfileResponse {
    data: ProfileDto,
}

#[derive(Serialize, ToSchema)]
struct ProfileDto {
    public: PublicProfileDto,
    private: PrivateProfileDto,
    steps: Vec<StepDto>,
    #[schema(example = json!(["document", "creci", "photo", "address", "service_area"]))]
    missing_publishing_items: Vec<&'static str>,
    #[schema(required)]
    creci_check: Option<CreciCheckDto>,
}

#[derive(Serialize, ToSchema)]
struct StepDto {
    #[schema(example = "identification")]
    step: &'static str,
    #[schema(example = "not_started")]
    status: &'static str,
    version: i32,
}

#[derive(Serialize, ToSchema)]
struct PublicProfileDto {
    professional_name: Option<String>,
    photo_url: Option<String>,
    creci: PublicCreciDto,
    presentation: Option<String>,
    cities: Vec<String>,
    neighborhoods: Vec<String>,
    specialties: Vec<String>,
    languages: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct PublicCreciDto {
    number: Option<String>,
    state: Option<String>,
    #[schema(example = "individual")]
    r#type: Option<&'static str>,
    #[schema(example = "active")]
    status: Option<&'static str>,
}

#[derive(Serialize, ToSchema)]
struct PrivateProfileDto {
    full_name: Option<String>,
    document: Option<MaskedDto>,
    has_creci_card: bool,
    agency: Option<String>,
    position: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    phones: Vec<String>,
    website: Option<String>,
    social_links: Vec<SocialLinkDto>,
    experience: Option<String>,
    bank_name: Option<MaskedDto>,
    bank_branch: Option<MaskedDto>,
    bank_account: Option<MaskedDto>,
    bank_account_type: Option<MaskedDto>,
    pix_key: Option<MaskedDto>,
}

#[derive(Serialize, ToSchema)]
struct MaskedDto {
    #[schema(example = "cpf")]
    r#type: Option<&'static str>,
    #[schema(example = "25")]
    ending: Option<String>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct SocialLinkDto {
    #[serde(default)]
    network: String,
    #[serde(default)]
    address: String,
}

fn ending(value: &str) -> Option<String> {
    let characters: Vec<char> = value.chars().filter(|c| c.is_alphanumeric()).collect();
    (characters.len() >= MIN_CHARS_TO_SHOW_ENDING).then(|| {
        characters[characters.len() - ENDING_CHARS..]
            .iter()
            .collect()
    })
}

fn hidden<T>(value: Option<T>) -> Option<MaskedDto> {
    value.map(|_| MaskedDto {
        r#type: None,
        ending: None,
    })
}

impl PublicProfileDto {
    fn new(profile: &Profile, photo_url: Option<String>) -> Self {
        let creci = profile.creci().clone();
        let area = profile.service_area().clone();
        let presentation = profile.presentation().clone();
        Self {
            professional_name: profile.identification().professional_name.clone(),
            photo_url,
            creci: PublicCreciDto {
                number: creci.number,
                state: creci.state,
                r#type: creci.creci_type.map(CreciType::as_str),
                status: creci.status.map(CreciStatus::as_str),
            },
            presentation: presentation.presentation,
            cities: area.cities,
            neighborhoods: area.neighborhoods,
            specialties: area.specialties,
            languages: presentation.languages,
        }
    }
}

impl From<&Profile> for PrivateProfileDto {
    fn from(profile: &Profile) -> Self {
        let identification = profile.identification();
        let creci = profile.creci().clone();
        let contact = profile.contact().clone();
        let bank = profile.bank_details();
        Self {
            full_name: identification.full_name.clone(),
            document: identification.document.as_ref().map(|document| MaskedDto {
                r#type: Some(document.document_type().as_str()),
                ending: ending(document.number()),
            }),
            has_creci_card: profile.file(ProfileFile::CreciCard).is_some(),
            agency: creci.agency,
            position: creci.position,
            zip_code: contact.zip_code,
            street: contact.street,
            number: contact.number,
            complement: contact.complement,
            district: contact.district,
            city: contact.city,
            state: contact.state,
            phones: contact.phones,
            website: contact.website,
            social_links: contact
                .social_links
                .into_iter()
                .map(|link| SocialLinkDto {
                    network: link.network,
                    address: link.address,
                })
                .collect(),
            experience: profile.presentation().experience.clone(),
            bank_name: hidden(bank.bank_name.as_ref()),
            bank_branch: hidden(bank.branch.as_ref()),
            bank_account: bank.account.as_ref().map(|account| MaskedDto {
                r#type: None,
                ending: ending(account),
            }),
            bank_account_type: hidden(bank.account_type),
            pix_key: bank.pix_key.as_ref().map(|key| MaskedDto {
                r#type: Some(key.key_type().as_str()),
                ending: ending(key.value()),
            }),
        }
    }
}

impl ProfileResponse {
    pub fn new(view: ProfileView, creci_check: Option<CreciCheckView>) -> Self {
        let profile = view.profile;
        Self {
            data: ProfileDto {
                private: PrivateProfileDto::from(&profile),
                steps: ProfileStep::ALL
                    .iter()
                    .map(|step| StepDto {
                        step: step.as_str(),
                        status: profile.step_status(*step).as_str(),
                        version: profile.version(*step),
                    })
                    .collect(),
                missing_publishing_items: profile
                    .missing_publishing_items()
                    .into_iter()
                    .map(|item| item.as_str())
                    .collect(),
                public: PublicProfileDto::new(&profile, view.photo_url),
                creci_check: creci_check.map(Into::into),
            },
        }
    }
}

fn sent<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Deserialize, ToSchema)]
pub struct TypedValueBody {
    #[serde(default)]
    r#type: String,
    #[serde(default)]
    value: String,
}

#[derive(Deserialize, ToSchema)]
pub struct IdentificationBody {
    pub version: i32,
    #[serde(default)]
    full_name: Option<String>,
    #[serde(default)]
    professional_name: Option<String>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<TypedValueBody>)]
    document: Option<Option<TypedValueBody>>,
}

impl TryFrom<IdentificationBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: IdentificationBody) -> Result<Self, Self::Error> {
        let parse = |document: TypedValueBody| {
            let document_type = DocumentType::parse(&document.r#type)
                .ok_or_else(|| UseCaseError::validation("document", "Escolha CPF ou CNPJ."))?;
            Document::parse(document_type, &document.value)
        };
        Ok(StepChange::Identification {
            full_name: body.full_name,
            professional_name: body.professional_name,
            document: body
                .document
                .map(|document| document.map(parse).transpose())
                .transpose()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct CreciBody {
    pub version: i32,
    #[serde(default)]
    number: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    #[schema(example = "individual")]
    r#type: Option<String>,
    #[serde(default)]
    #[schema(example = "active")]
    status: Option<String>,
    #[serde(default)]
    agency: Option<String>,
    #[serde(default)]
    position: Option<String>,
}

impl TryFrom<CreciBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: CreciBody) -> Result<Self, Self::Error> {
        Ok(StepChange::Creci(Creci {
            number: body.number,
            state: body.state,
            creci_type: CreciType::parse_optional("type", body.r#type)?,
            status: CreciStatus::parse_optional("status", body.status)?,
            agency: body.agency,
            position: body.position,
        }))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ContactBody {
    pub version: i32,
    #[serde(default)]
    zip_code: Option<String>,
    #[serde(default)]
    street: Option<String>,
    #[serde(default)]
    number: Option<String>,
    #[serde(default)]
    complement: Option<String>,
    #[serde(default)]
    district: Option<String>,
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    phones: Vec<String>,
    #[serde(default)]
    website: Option<String>,
    #[serde(default)]
    social_links: Vec<SocialLinkDto>,
}

impl TryFrom<ContactBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: ContactBody) -> Result<Self, Self::Error> {
        Ok(StepChange::Contact(Contact {
            zip_code: body.zip_code,
            street: body.street,
            number: body.number,
            complement: body.complement,
            district: body.district,
            city: body.city,
            state: body.state,
            phones: body.phones,
            website: body.website,
            social_links: body
                .social_links
                .into_iter()
                .map(|link| SocialLink {
                    network: link.network,
                    address: link.address,
                })
                .collect(),
        }))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ServiceAreaBody {
    pub version: i32,
    #[serde(default)]
    cities: Vec<String>,
    #[serde(default)]
    neighborhoods: Vec<String>,
    #[serde(default)]
    specialties: Vec<String>,
}

impl TryFrom<ServiceAreaBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: ServiceAreaBody) -> Result<Self, Self::Error> {
        Ok(StepChange::ServiceArea(ServiceArea {
            cities: body.cities,
            neighborhoods: body.neighborhoods,
            specialties: body.specialties,
        }))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct PresentationBody {
    pub version: i32,
    #[serde(default)]
    presentation: Option<String>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    experience: Option<String>,
}

impl TryFrom<PresentationBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: PresentationBody) -> Result<Self, Self::Error> {
        Ok(StepChange::Presentation(Presentation {
            presentation: body.presentation,
            languages: body.languages,
            experience: body.experience,
        }))
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "Every field: omit to keep the saved value, null to clear it")]
pub struct BankDetailsBody {
    pub version: i32,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    bank_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    bank_branch: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    bank_account: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>, example = "checking")]
    bank_account_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<TypedValueBody>)]
    pix_key: Option<Option<TypedValueBody>>,
}

impl TryFrom<BankDetailsBody> for StepChange {
    type Error = UseCaseError;

    fn try_from(body: BankDetailsBody) -> Result<Self, Self::Error> {
        Ok(StepChange::BankDetails {
            bank_name: body.bank_name,
            branch: body.bank_branch,
            account: body.bank_account,
            account_type: body
                .bank_account_type
                .map(|value| AccountType::parse_optional("bank_account_type", value))
                .transpose()?,
            pix_key: body
                .pix_key
                .map(|key| {
                    key.map(|key| PixKey::parse(&key.r#type, &key.value))
                        .transpose()
                })
                .transpose()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RevealBody {
    #[serde(default)]
    #[schema(example = "document")]
    pub field: String,
}

#[derive(Serialize, ToSchema)]
pub struct RevealResponse {
    pub data: RevealedDto,
}

#[derive(Serialize, ToSchema)]
pub struct RevealedDto {
    pub value: String,
}
