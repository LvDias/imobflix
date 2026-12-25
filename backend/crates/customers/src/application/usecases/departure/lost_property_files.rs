use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::lost_files::{AcceptedLoss, FileState, check_who_decided, refused, state, tell};
use crate::application::ports::{LostBy, WaitingMailer};
use crate::application::repositories::traits::{
    FilesOfProperty, LostPropertyFileRepository, LostReason, PropertyLoss,
};

/// As `LostFilesUseCase`, of a property: its copy or its arrival waits whole for a file that is not there.
pub struct LostPropertyFilesUseCase {
    pub files: Arc<dyn LostPropertyFileRepository>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub storage: Arc<dyn Storage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPropertyFile {
    pub kind: String,
    pub file_id: Uuid,
    pub width: Option<i32>,
    /// None: it was not copied yet.
    pub outside: Option<FileState>,
    pub original: FileState,
}

impl CheckedPropertyFile {
    /// Of the one that the next step reads.
    fn needed(&self) -> FileState {
        self.outside.unwrap_or(self.original)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPropertyFiles {
    pub files: Vec<CheckedPropertyFile>,
    pub losses: Vec<PropertyLoss>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptPropertyLoss {
    pub departure_id: Uuid,
    pub property_id: Uuid,
    pub file_ids: Vec<Uuid>,
    pub reason: LostReason,
    pub decided_by: String,
}

impl LostPropertyFilesUseCase {
    pub async fn show(
        &self,
        departure_id: Uuid,
        property_id: Uuid,
    ) -> Result<CheckedPropertyFiles, UseCaseError> {
        let found = self.read(departure_id, property_id).await?;
        Ok(self.check(&found).await)
    }

    pub async fn accept(
        &self,
        body: AcceptPropertyLoss,
        now: OffsetDateTime,
    ) -> Result<AcceptedLoss, UseCaseError> {
        let decided_by = check_who_decided(&body.decided_by)?;
        let seen = self.read(body.departure_id, body.property_id).await?;
        // Before the lock: a slow storage would keep the property locked.
        let checked = self.check(&seen).await;
        let losses = losses_of(&checked, &body.file_ids, body.reason, now)?;
        let accepted = self.files.accept(&seen, &losses, body.reason, decided_by);
        if !accepted.await? {
            return refused("something changed meanwhile, run it again");
        }
        let ids = losses.iter().map(|loss| loss.id).collect();
        let of = LostBy::Property(body.property_id);
        Ok(tell(self.mailer.as_ref(), body.departure_id, of, ids, now).await)
    }

    pub async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError> {
        if self.files.undo(loss_id, now).await? {
            return Ok(());
        }
        refused(
            "there is nothing to undo: it ended, or the property already went on without the file",
        )
    }

    async fn read(
        &self,
        departure_id: Uuid,
        property_id: Uuid,
    ) -> Result<FilesOfProperty, UseCaseError> {
        let found = self.files.read(departure_id, property_id).await?;
        found.ok_or(UseCaseError::NotFound("property"))
    }

    async fn check(&self, seen: &FilesOfProperty) -> CheckedPropertyFiles {
        let storage = self.storage.as_ref();
        let mut files = Vec::with_capacity(seen.files.len());
        for file in &seen.files {
            let outside = match &file.outside {
                Some((key, sha256)) => {
                    Some(state(storage, seen.departure_id, Some((key, Some(&sha256[..])))).await)
                }
                None => None,
            };
            let original = file.original.as_ref();
            let original = original.map(|(key, sha256)| (key, sha256.as_deref()));
            files.push(CheckedPropertyFile {
                kind: file.kind.clone(),
                file_id: file.file_id,
                width: file.width,
                outside,
                original: state(storage, seen.workspace_id, original).await,
            });
        }
        CheckedPropertyFiles {
            files,
            losses: seen.losses.clone(),
        }
    }
}

/// One for each id: a photo goes whole, or not at all.
fn losses_of(
    checked: &CheckedPropertyFiles,
    ids: &[Uuid],
    reason: LostReason,
    now: OffsetDateTime,
) -> Result<Vec<PropertyLoss>, UseCaseError> {
    if ids.is_empty() || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return refused("give each file once");
    }
    let mut losses = Vec::with_capacity(ids.len());
    for id in ids {
        let parts = checked.files.iter().filter(|file| file.file_id == *id);
        let parts: Vec<&CheckedPropertyFile> = parts.collect();
        if parts.is_empty() {
            return refused(format!("{id} is not a file of this property"));
        }
        if checked.losses.iter().any(|loss| loss.file_id == *id) {
            return refused(format!("{id} was already decided"));
        }
        if parts.iter().any(|part| part.needed() == FileState::Unread) {
            return refused(format!("{id} could not be read, which is not a loss"));
        }
        if parts.iter().all(|part| part.needed() == FileState::Whole) {
            return refused(format!("{id} is there and whole"));
        }
        // The term keeps the property while the agency has any file of it, also one that is not as it was.
        let is_lost = reason == LostReason::Lost;
        let is_gone = |part: &CheckedPropertyFile| {
            part.outside.is_some() && part.needed() != FileState::Whole
        };
        let mut originals = parts.iter().filter(|part| is_lost || is_gone(part));
        if originals.any(|part| part.original == FileState::Unread) {
            return refused(format!("the original of {id} could not be read, try later"));
        }
        if is_lost && parts.iter().any(|part| part.original != FileState::Missing) {
            return refused(format!(
                "the agency still has the original of {id}, or another size of the photo: copy it, or give it by hand"
            ));
        }
        losses.push(PropertyLoss {
            id: Uuid::now_v7(),
            file_id: *id,
            decided_at: now,
        });
    }
    Ok(losses)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn part(id: Uuid, outside: Option<FileState>, original: FileState) -> CheckedPropertyFile {
        CheckedPropertyFile {
            kind: "photo".into(),
            file_id: id,
            width: None,
            outside,
            original,
        }
    }

    fn decided(files: &[(Option<FileState>, FileState)], reason: LostReason) -> bool {
        let id = Uuid::now_v7();
        let files = files
            .iter()
            .map(|(outside, original)| part(id, *outside, *original));
        let checked = CheckedPropertyFiles {
            files: files.collect(),
            losses: Vec::new(),
        };
        losses_of(&checked, &[id], reason, NOW).is_ok()
    }

    #[test]
    fn only_a_file_that_the_next_step_does_not_find_is_decided() {
        use FileState::{Changed, Missing, Unread, Whole};
        use LostReason::{ByHand, Lost};
        // Before the copy, only the original counts.
        assert!(decided(&[(None, Missing)], Lost));
        assert!(!decided(&[(None, Changed)], Lost));
        assert!(decided(&[(None, Changed)], ByHand));
        assert!(!decided(&[(None, Whole)], ByHand));
        assert!(!decided(&[(None, Unread)], Lost));
        // Then the one of the package, and the original may still be copied.
        assert!(decided(&[(Some(Missing), Missing)], Lost));
        assert!(decided(&[(Some(Changed), Missing)], Lost));
        assert!(!decided(&[(Some(Changed), Changed)], Lost));
        assert!(decided(&[(Some(Changed), Changed)], ByHand));
        assert!(!decided(&[(Some(Missing), Whole)], Lost));
        assert!(decided(&[(Some(Missing), Whole)], ByHand));
        assert!(!decided(&[(Some(Missing), Unread)], ByHand));
        assert!(!decided(&[(Some(Whole), Missing)], Lost));
        assert!(!decided(&[(Some(Unread), Missing)], Lost));
        // A photo that lost one version.
        assert!(!decided(&[(None, Whole), (None, Missing)], Lost));
        assert!(decided(&[(None, Whole), (None, Missing)], ByHand));
        assert!(decided(&[(None, Missing), (None, Missing)], Lost));
        assert!(!decided(&[(None, Missing), (None, Changed)], Lost));
        let lost_outside = [(Some(Missing), Missing), (Some(Whole), Whole)];
        assert!(!decided(&lost_outside, Lost));
        assert!(decided(&lost_outside, ByHand));
        assert!(!decided(
            &[(Some(Missing), Missing), (Some(Whole), Unread)],
            Lost
        ));
        assert!(!decided(&[(None, Unread), (None, Missing)], Lost));
        assert!(!decided(&[(None, Whole), (None, Whole)], Lost));
    }

    #[test]
    fn each_file_of_the_property_is_decided_once() {
        let [one, other] = [1, 2].map(Uuid::from_u128);
        let mut checked = CheckedPropertyFiles {
            files: vec![
                part(one, None, FileState::Missing),
                part(other, None, FileState::Missing),
            ],
            losses: Vec::new(),
        };
        let losses = |checked: &CheckedPropertyFiles, ids: &[Uuid]| {
            losses_of(checked, ids, LostReason::Lost, NOW)
                .map(|losses| losses.len())
                .ok()
        };
        assert_eq!(losses(&checked, &[one, other]), Some(2));
        for wrong in [&[][..], &[one, one], &[Uuid::from_u128(3)]] {
            assert_eq!(losses(&checked, wrong), None, "{wrong:?}");
        }
        checked.losses = losses_of(&checked, &[one], LostReason::Lost, NOW).unwrap();
        assert_eq!(losses(&checked, &[one]), None);
        assert_eq!(losses(&checked, &[other]), Some(1));
    }
}
