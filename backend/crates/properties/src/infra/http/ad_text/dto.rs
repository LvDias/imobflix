use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::super::options::PropertyAdChannelDto;
use crate::application::usecases::ad_text::{AdTextView, AdTextsView};

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "version is the one of the text, 0 when the channel has none; source_hash is the one of the list that the person read"
)]
pub struct SavePropertyAdTextBody {
    pub version: i64,
    #[schema(min_length = 64, max_length = 64)]
    pub source_hash: String,
    /// Up to 3000 characters in portal, 2200 in instagram and 4096 in whatsapp
    #[schema(min_length = 1, max_length = 4096)]
    pub text: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemovePropertyAdTextQuery {
    pub version: i64,
}

#[derive(Serialize, ToSchema)]
struct PropertyAdTextDto {
    channel: PropertyAdChannelDto,
    text: String,
    version: i64,
    /// What may be said of the property is not what it was when the text was saved
    has_changed_property: bool,
    /// Sentences to show beside the text, worked out now. They refuse nothing
    warnings: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct PropertyAdTextsDto {
    /// Of the property now, to send back when saving
    source_hash: String,
    /// Only the channels that have a text
    texts: Vec<PropertyAdTextDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyAdTextsResponse {
    data: PropertyAdTextsDto,
}

impl From<AdTextView> for PropertyAdTextDto {
    fn from(view: AdTextView) -> Self {
        Self {
            channel: view.channel.into(),
            text: view.text,
            version: view.version,
            has_changed_property: view.has_changed_property,
            warnings: view.warnings,
        }
    }
}

impl From<AdTextsView> for PropertyAdTextsResponse {
    fn from(view: AdTextsView) -> Self {
        Self {
            data: PropertyAdTextsDto {
                source_hash: view.source_hash,
                texts: view.texts.into_iter().map(Into::into).collect(),
            },
        }
    }
}
