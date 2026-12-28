use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::application::usecases::photo_logo::PhotoLogoView;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ChangePhotoLogoQuery {
    /// The one of the logo on screen, zero before the first.
    pub version: i32,
}

#[derive(Serialize, ToSchema)]
pub struct PhotoLogoDto {
    /// Lasts 10 minutes. Null without a logo.
    #[schema(required = true)]
    logo_url: Option<String>,
    version: i32,
    can_change: bool,
    /// The ready photos of properties and developments, without the ones of floor plans.
    photos_total: i64,
    /// The ones among them that still show another logo, or none.
    photos_waiting: i64,
    /// The ones that could not be made again: they stay with another logo, or none, until the next change.
    photos_failed: i64,
}

#[derive(Serialize, ToSchema)]
pub struct PhotoLogoResponse {
    pub data: PhotoLogoDto,
}

impl From<PhotoLogoView> for PhotoLogoResponse {
    fn from(view: PhotoLogoView) -> Self {
        Self {
            data: PhotoLogoDto {
                logo_url: view.url,
                version: view.version,
                can_change: view.can_change,
                photos_total: view.progress.total,
                photos_waiting: view.progress.waiting,
                photos_failed: view.progress.failed,
            },
        }
    }
}
