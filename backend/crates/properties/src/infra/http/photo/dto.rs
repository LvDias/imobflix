use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::photo::{AlbumView, PhotoView};
use crate::infra::http::options::PropertyPhotoStatusDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SendPropertyPhotoQuery {
    /// Made by the page for each photo. Repeating it gives the photo already sent.
    pub action_id: Uuid,
    /// The same for the photos chosen together.
    pub batch_id: Uuid,
    /// The place of the photo among the ones chosen together.
    #[param(minimum = 1, maximum = 100)]
    pub place: i16,
}

#[derive(Deserialize, ToSchema)]
pub struct OrderPropertyPhotosBody {
    /// The one of the list on screen.
    pub version: i64,
    /// Every photo of the property, in the new order.
    pub photo_ids: Vec<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdatePropertyPhotoBody {
    /// Null or empty leaves the photo without a caption.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 120)]
    pub caption: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPhotoVersionDto {
    width: u32,
    height: u32,
    /// Lasts 10 minutes. Ask for the list again after it.
    url: String,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPhotoDto {
    id: Uuid,
    status: PropertyPhotoStatusDto,
    is_cover: bool,
    caption: Option<String>,
    /// WebP, from the smallest to the largest. Empty while the photo is not ready.
    versions: Vec<PropertyPhotoVersionDto>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<PhotoView> for PropertyPhotoDto {
    fn from(shown: PhotoView) -> Self {
        let record = shown.photo.record();
        let versions = shown.addresses.into_iter();
        Self {
            id: record.id,
            status: record.status.into(),
            is_cover: shown.is_cover,
            caption: record.caption.clone(),
            versions: versions
                .map(|(version, url)| PropertyPhotoVersionDto {
                    width: version.width,
                    height: version.height,
                    url,
                })
                .collect(),
            created_at: record.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPhotoResponse {
    pub data: PropertyPhotoDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPhotoListMeta {
    /// Changes when a photo comes in, leaves or moves.
    version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPhotoListResponse {
    data: Vec<PropertyPhotoDto>,
    meta: PropertyPhotoListMeta,
}

impl From<AlbumView> for PropertyPhotoListResponse {
    fn from(album: AlbumView) -> Self {
        Self {
            data: album.photos.into_iter().map(Into::into).collect(),
            meta: PropertyPhotoListMeta {
                version: album.version,
            },
        }
    }
}
