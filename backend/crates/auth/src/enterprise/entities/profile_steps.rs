use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::profile_text::{
    at_most, code, contact_phone, line, list, paragraph, social_address, state, website, zip_code,
};
use crate::enterprise::value_objects::{
    AccountType, CreciStatus, CreciType, Document, PixKey, ProfileStep,
};

const MAX_NAME: usize = 120;
const MAX_PARAGRAPH: usize = 2_000;
const MAX_CODE: usize = 20;
const MAX_PHONES: usize = 5;
const MAX_SOCIAL_LINKS: usize = 10;

#[derive(Clone, Default, PartialEq)]
pub struct Identification {
    pub full_name: Option<String>,
    pub professional_name: Option<String>,
    pub document: Option<Document>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Creci {
    pub number: Option<String>,
    pub state: Option<String>,
    pub creci_type: Option<CreciType>,
    pub status: Option<CreciStatus>,
    pub agency: Option<String>,
    pub position: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct SocialLink {
    pub network: String,
    pub address: String,
}

#[derive(Clone, Default, PartialEq)]
pub struct Contact {
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub district: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub phones: Vec<String>,
    pub website: Option<String>,
    pub social_links: Vec<SocialLink>,
}

#[derive(Clone, Default, PartialEq)]
pub struct ServiceArea {
    pub cities: Vec<String>,
    pub neighborhoods: Vec<String>,
    pub specialties: Vec<String>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Presentation {
    pub presentation: Option<String>,
    pub languages: Vec<String>,
    pub experience: Option<String>,
}

#[derive(Clone, Default, PartialEq)]
pub struct BankDetails {
    pub bank_name: Option<String>,
    pub branch: Option<String>,
    pub account: Option<String>,
    pub account_type: Option<AccountType>,
    pub pix_key: Option<PixKey>,
}

#[derive(Clone, PartialEq)]
pub enum StepData {
    Identification(Identification),
    Creci(Creci),
    Contact(Contact),
    ServiceArea(ServiceArea),
    Presentation(Presentation),
    BankDetails(BankDetails),
}

impl StepData {
    pub fn step(&self) -> ProfileStep {
        match self {
            StepData::Identification(_) => ProfileStep::Identification,
            StepData::Creci(_) => ProfileStep::Creci,
            StepData::Contact(_) => ProfileStep::Contact,
            StepData::ServiceArea(_) => ProfileStep::ServiceArea,
            StepData::Presentation(_) => ProfileStep::Presentation,
            StepData::BankDetails(_) => ProfileStep::BankDetails,
        }
    }

    pub fn validated(self) -> Result<Self, UseCaseError> {
        Ok(match self {
            StepData::Identification(data) => StepData::Identification(Identification {
                full_name: line("full_name", data.full_name, MAX_NAME)?,
                professional_name: line("professional_name", data.professional_name, MAX_NAME)?,
                document: data.document,
            }),
            StepData::Creci(data) => StepData::Creci(Creci {
                number: code(
                    "number",
                    data.number,
                    MAX_CODE,
                    "Número do CRECI inválido. Digite como está na sua carteira.",
                )?,
                state: state(data.state)?,
                creci_type: data.creci_type,
                status: data.status,
                agency: line("agency", data.agency, MAX_NAME)?,
                position: line("position", data.position, MAX_NAME)?,
            }),
            StepData::Contact(data) => StepData::Contact(Contact {
                zip_code: zip_code(data.zip_code)?,
                street: line("street", data.street, MAX_NAME)?,
                number: line("number", data.number, MAX_CODE)?,
                complement: line("complement", data.complement, MAX_NAME)?,
                district: line("district", data.district, MAX_NAME)?,
                city: line("city", data.city, MAX_NAME)?,
                state: state(data.state)?,
                phones: phones(data.phones)?,
                website: website("website", data.website)?,
                social_links: social_links(data.social_links)?,
            }),
            StepData::ServiceArea(data) => StepData::ServiceArea(ServiceArea {
                cities: list("cities", data.cities)?,
                neighborhoods: list("neighborhoods", data.neighborhoods)?,
                specialties: list("specialties", data.specialties)?,
            }),
            StepData::Presentation(data) => StepData::Presentation(Presentation {
                presentation: paragraph("presentation", data.presentation, MAX_PARAGRAPH)?,
                languages: list("languages", data.languages)?,
                experience: paragraph("experience", data.experience, MAX_PARAGRAPH)?,
            }),
            StepData::BankDetails(data) => StepData::BankDetails(BankDetails {
                bank_name: line("bank_name", data.bank_name, MAX_NAME)?,
                branch: code(
                    "bank_branch",
                    data.branch,
                    MAX_CODE,
                    "Agência inválida. Confira os números.",
                )?,
                account: code(
                    "bank_account",
                    data.account,
                    MAX_CODE,
                    "Conta inválida. Informe os números com o dígito.",
                )?,
                account_type: data.account_type,
                pix_key: data.pix_key,
            }),
        })
    }
}

fn phones(values: Vec<String>) -> Result<Vec<String>, UseCaseError> {
    let mut phones = Vec::new();
    for (index, value) in at_most("phones", values, MAX_PHONES)?
        .into_iter()
        .enumerate()
    {
        phones.extend(contact_phone(&format!("phones[{index}]"), value)?);
    }
    Ok(phones)
}

fn social_links(links: Vec<SocialLink>) -> Result<Vec<SocialLink>, UseCaseError> {
    let mut kept = Vec::new();
    for (index, link) in at_most("social_links", links, MAX_SOCIAL_LINKS)?
        .into_iter()
        .enumerate()
    {
        let network_field = format!("social_links[{index}].network");
        let address_field = format!("social_links[{index}].address");
        let network = line(&network_field, Some(link.network), MAX_CODE)?;
        let address = social_address(&address_field, link.address)?;
        match (network, address) {
            (Some(network), Some(address)) => kept.push(SocialLink { network, address }),
            (None, None) => {}
            (None, _) => {
                return Err(UseCaseError::validation(
                    &network_field,
                    "Informe a rede social.",
                ));
            }
            (_, None) => {
                return Err(UseCaseError::validation(
                    &address_field,
                    "Informe o endereço do perfil.",
                ));
            }
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused_field(step: StepData) -> String {
        let error = step.validated().err().unwrap();
        assert_eq!(error.status().as_u16(), 422);
        error.body().error.field.unwrap()
    }

    fn text(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    #[test]
    fn empty_steps_are_valid() {
        for step in [
            StepData::Identification(Identification::default()),
            StepData::Creci(Creci::default()),
            StepData::Contact(Contact::default()),
            StepData::ServiceArea(ServiceArea::default()),
            StepData::Presentation(Presentation::default()),
            StepData::BankDetails(BankDetails::default()),
        ] {
            assert!(step.clone().validated().unwrap() == step);
        }
    }

    #[test]
    fn a_wrong_format_points_to_its_field() {
        assert_eq!(
            refused_field(StepData::Creci(Creci {
                number: text("sem número"),
                ..Creci::default()
            })),
            "number"
        );
        assert_eq!(
            refused_field(StepData::Contact(Contact {
                phones: vec!["62 3200-0000".into(), "1".into()],
                ..Contact::default()
            })),
            "phones[1]"
        );
        assert_eq!(
            refused_field(StepData::Contact(Contact {
                social_links: vec![SocialLink {
                    network: "Instagram".into(),
                    address: "javascript:alert(1)".into()
                }],
                ..Contact::default()
            })),
            "social_links[0].address"
        );
        assert_eq!(
            refused_field(StepData::Contact(Contact {
                social_links: vec![SocialLink {
                    network: String::new(),
                    address: "@ana".into()
                }],
                ..Contact::default()
            })),
            "social_links[0].network"
        );
        assert_eq!(
            refused_field(StepData::BankDetails(BankDetails {
                account: text("conta"),
                ..BankDetails::default()
            })),
            "bank_account"
        );
        assert_eq!(
            refused_field(StepData::Presentation(Presentation {
                presentation: Some("a".repeat(2_001)),
                ..Presentation::default()
            })),
            "presentation"
        );
    }
}
