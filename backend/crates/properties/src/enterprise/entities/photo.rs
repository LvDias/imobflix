use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{
    CAPTION, PhotoOwner, PhotoStatus, PhotoType, PhotoVersion, text,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub owner: PhotoOwner,
    pub file_id: Uuid,
    pub action_id: Uuid,
    pub sent_by_member_id: Uuid,
    pub batch_id: Uuid,
    pub batch_place: i16,
    pub status: PhotoStatus,
    pub caption: Option<String>,
    pub photo_type: PhotoType,
    pub sha256: [u8; 32],
    pub size_bytes: i64,
    pub versions: Vec<PhotoVersion>,
    /// The one of the account that the versions carry, zero before there was any.
    pub logo_version: i32,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo(PhotoRecord);

impl Photo {
    pub const FOLDER: &str = "property-photos";

    pub fn new(record: PhotoRecord) -> Result<Self, UseCaseError> {
        if !(1..=100).contains(&record.batch_place) {
            let word = record.owner.kind().word();
            let message = format!("Informe o lugar da {word} no envio, de 1 a 100.");
            return Err(UseCaseError::validation("place", &message));
        }
        Ok(Self(record))
    }

    pub fn restore(record: PhotoRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &PhotoRecord {
        &self.0
    }

    pub fn caption(value: Option<String>) -> Result<Option<String>, UseCaseError> {
        text::line("caption", value, CAPTION)
    }

    pub fn file_id_of(key: &str) -> Option<Uuid> {
        let (folder, rest) = key.split_once('/')?;
        let (file_id, _) = rest.split_once('/')?;
        (folder == Self::FOLDER)
            .then(|| Uuid::parse_str(file_id).ok())
            .flatten()
    }

    /// The version of the logo in the name of a prepared version. None for the original.
    pub fn logo_version_of(key: &str) -> Option<i32> {
        let name = key.rsplit('/').next()?.strip_suffix(".webp")?;
        match name.split_once('-') {
            Some((_, version)) => version.parse().ok(),
            None => Some(0),
        }
    }

    /// The same, with the names that its versions have with this logo.
    pub fn with_logo(&self, logo_version: i32) -> Self {
        Self(PhotoRecord {
            logo_version,
            ..self.0.clone()
        })
    }

    /// Every file that is recorded.
    pub fn keys(&self) -> Vec<String> {
        let versions = self.0.versions.iter();
        let mut keys: Vec<String> = versions.map(|version| self.version_key(*version)).collect();
        keys.push(self.original_key());
        keys
    }

    pub fn folder(&self) -> String {
        format!("{}/{}", Self::FOLDER, self.0.file_id)
    }

    /// Never signed nor sent to anyone: it keeps the place where the photo was taken.
    pub fn original_key(&self) -> String {
        format!("{}/original", self.folder())
    }

    /// Another logo has other names, so that no address gives the old picture. `deploy/backup/cited.sql` says them too.
    pub fn version_key(&self, version: PhotoVersion) -> String {
        match self.0.logo_version {
            0 => format!("{}/{}.webp", self.folder(), version.width),
            logo => format!("{}/{}-{logo}.webp", self.folder(), version.width),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotoPlace {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub batch_place: i16,
}

/// Photos of one batch arrive in any order, and stay in the one that the person chose.
pub fn placed(photos: &[PhotoPlace], new: PhotoPlace) -> Vec<Uuid> {
    let is_before =
        |photo: &PhotoPlace| photo.batch_id == new.batch_id && photo.batch_place <= new.batch_place;
    let is_after =
        |photo: &PhotoPlace| photo.batch_id == new.batch_id && photo.batch_place > new.batch_place;
    let index = photos
        .iter()
        .rposition(is_before)
        .map(|index| index + 1)
        .or_else(|| photos.iter().position(is_after))
        .unwrap_or(photos.len());
    let mut ids: Vec<Uuid> = photos.iter().map(|photo| photo.id).collect();
    ids.insert(index, new.id);
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_that_arrive_out_of_order_stay_in_the_order_of_the_batch() {
        let [first, second] = [(); 2].map(|()| Uuid::now_v7());
        let arrivals = [
            (first, 3),
            (first, 1),
            (second, 2),
            (first, 4),
            (first, 2),
            (second, 1),
        ];
        let mut photos: Vec<PhotoPlace> = Vec::new();
        for (batch_id, batch_place) in arrivals {
            let new = PhotoPlace {
                id: Uuid::now_v7(),
                batch_id,
                batch_place,
            };
            let ids = placed(&photos, new);
            photos.push(new);
            photos.sort_by_key(|photo| ids.iter().position(|id| *id == photo.id));
        }
        let order: Vec<_> = photos
            .iter()
            .map(|photo| (photo.batch_id, photo.batch_place))
            .collect();
        assert_eq!(
            order,
            [
                (first, 1),
                (first, 2),
                (first, 3),
                (first, 4),
                (second, 1),
                (second, 2)
            ]
        );
    }

    #[test]
    fn only_the_files_of_photos_are_recognized() {
        let id = Uuid::now_v7();
        for (key, expected) in [
            (format!("property-photos/{id}/original"), Some(id)),
            (format!("property-photos/{id}/320.webp"), Some(id)),
            (format!("contact-documents/{id}/a"), None),
            ("property-photos/a/original".into(), None),
            ("property-photos".into(), None),
        ] {
            assert_eq!(Photo::file_id_of(&key), expected, "{key}");
        }
    }

    #[test]
    fn the_name_of_a_version_says_its_logo() {
        for (name, expected) in [
            ("320.webp", Some(0)),
            ("320-7.webp", Some(7)),
            ("320-a.webp", None),
            ("original", None),
        ] {
            let key = format!("property-photos/{}/{name}", Uuid::now_v7());
            assert_eq!(Photo::logo_version_of(&key), expected, "{name}");
        }
    }
}
