use uuid::Uuid;

/// Drawn on the photos of an account. The default is the one of an account that never had any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhotoLogo {
    /// Goes up with every change, also when it is removed.
    pub version: i32,
    pub storage_key: Option<String>,
}

impl PhotoLogo {
    pub const FOLDER: &str = "photo-logos";

    pub fn new_key() -> String {
        format!("{}/{}.png", Self::FOLDER, Uuid::now_v7())
    }

    /// Of a file of a logo, with when it was sent.
    pub fn file_id_of(key: &str) -> Option<Uuid> {
        let (folder, name) = key.split_once('/')?;
        let file_id = name.strip_suffix(".png")?;
        (folder == Self::FOLDER)
            .then(|| Uuid::parse_str(file_id).ok())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_of_logos_are_recognized() {
        assert!(PhotoLogo::file_id_of(&PhotoLogo::new_key()).is_some());
        let id = Uuid::now_v7();
        for key in [
            format!("property-photos/{id}.png"),
            format!("photo-logos/{id}"),
            "photo-logos/a.png".into(),
        ] {
            assert_eq!(PhotoLogo::file_id_of(&key), None, "{key}");
        }
    }
}
