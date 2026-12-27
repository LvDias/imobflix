use uuid::Uuid;

use super::Profile;
use super::creci_check::CreciCheckAnswer;
use crate::enterprise::value_objects::{CreciType, ProfileFile, PublishingItem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicCreci {
    pub number: String,
    pub state: String,
    pub is_company: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingBrokerItem {
    ProfessionalName,
    Publishing(PublishingItem),
}

/// Only what a site may show of the profile, and what is missing in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicBroker {
    pub user_id: Uuid,
    pub professional_name: Option<String>,
    pub creci: Option<PublicCreci>,
    pub presentation: Option<String>,
    pub cities: Vec<String>,
    pub neighborhoods: Vec<String>,
    pub specialties: Vec<String>,
    pub languages: Vec<String>,
    /// Another one for each photo sent. It never leaves the server.
    pub photo_key: Option<String>,
    pub missing: Vec<MissingBrokerItem>,
    /// Of the same moment as the rest. Never shown: it only opens and closes.
    pub creci_check: CreciCheckAnswer,
}

impl PublicBroker {
    pub fn new(user_id: Uuid, profile: &Profile, creci_check: CreciCheckAnswer) -> Self {
        let creci = profile.creci();
        let area = profile.service_area();
        let presentation = profile.presentation();
        let professional_name = profile.identification().professional_name.clone();
        let missing = professional_name
            .is_none()
            .then_some(MissingBrokerItem::ProfessionalName)
            .into_iter()
            .chain(
                profile
                    .missing_publishing_items()
                    .into_iter()
                    .map(MissingBrokerItem::Publishing),
            )
            .collect();
        Self {
            user_id,
            professional_name,
            creci: creci
                .number
                .clone()
                .zip(creci.state.clone())
                .map(|(number, state)| PublicCreci {
                    number,
                    state,
                    is_company: creci.creci_type == Some(CreciType::Company),
                }),
            presentation: presentation.presentation.clone(),
            cities: area.cities.clone(),
            neighborhoods: area.neighborhoods.clone(),
            specialties: area.specialties.clone(),
            languages: presentation.languages.clone(),
            photo_key: profile
                .file(ProfileFile::Photo)
                .map(|photo| photo.key.clone()),
            missing,
            creci_check,
        }
    }
}
