use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::property_row::stored;
use crate::enterprise::entities::{Photo, PhotoRecord};
use crate::enterprise::value_objects::{PhotoOwner, PhotoStatus, PhotoType, PhotoVersion};

pub const COLUMNS: &str = "ph.id, ph.workspace_id, ph.property_id, ph.development_id, ph.floor_plan_id, \
     (SELECT f.development_id FROM properties.floor_plans f \
      WHERE f.workspace_id = ph.workspace_id AND f.id = ph.floor_plan_id) AS floor_plan_of, \
     ph.file_id, ph.action_id, \
     ph.sent_by_member_id, ph.batch_id, ph.batch_place, ph.status, ph.caption, ph.content_type, \
     ph.sha256, ph.size_bytes, ph.version_widths, ph.version_heights, ph.logo_version, \
     ph.attempts, ph.created_at";

#[derive(sqlx::FromRow)]
pub struct PhotoRow {
    id: Uuid,
    workspace_id: Uuid,
    property_id: Option<Uuid>,
    development_id: Option<Uuid>,
    floor_plan_id: Option<Uuid>,
    /// The development of the floor plan.
    floor_plan_of: Option<Uuid>,
    file_id: Uuid,
    action_id: Uuid,
    sent_by_member_id: Uuid,
    batch_id: Uuid,
    batch_place: i16,
    status: String,
    caption: Option<String>,
    content_type: String,
    sha256: Vec<u8>,
    size_bytes: i64,
    version_widths: Vec<i32>,
    version_heights: Vec<i32>,
    logo_version: i32,
    pub attempts: i16,
    created_at: OffsetDateTime,
}

impl TryFrom<PhotoRow> for Photo {
    type Error = UseCaseError;

    fn try_from(row: PhotoRow) -> Result<Self, UseCaseError> {
        let sizes = row.version_widths.iter().zip(&row.version_heights);
        let versions = sizes.map(|(width, height)| PhotoVersion {
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
        });
        let floor_plan = row.floor_plan_id.zip(row.floor_plan_of);
        let owner =
            (row.property_id.map(PhotoOwner::Property))
                .or(row.development_id.map(PhotoOwner::Development))
                .or(floor_plan
                    .map(|(id, development_id)| PhotoOwner::FloorPlan { development_id, id }));
        Ok(Photo::restore(PhotoRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            owner: stored("photos.owner", owner)?,
            file_id: row.file_id,
            action_id: row.action_id,
            sent_by_member_id: row.sent_by_member_id,
            batch_id: row.batch_id,
            batch_place: row.batch_place,
            status: stored("photos.status", PhotoStatus::parse(&row.status))?,
            caption: row.caption,
            photo_type: stored("photos.content_type", PhotoType::parse(&row.content_type))?,
            sha256: stored("photos.sha256", row.sha256.try_into().ok())?,
            size_bytes: row.size_bytes,
            versions: versions.collect(),
            logo_version: row.logo_version,
            created_at: row.created_at,
        }))
    }
}
