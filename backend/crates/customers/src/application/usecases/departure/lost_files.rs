use std::collections::HashSet;
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::{LossEmail, LostBy, WaitingMailer};
use crate::application::repositories::traits::{
    FileOfWhoLeft, FilesOfWhoLeft, Loss, LostFileRepository, LostReason,
};
use crate::enterprise::value_objects::original_term;

const MAX_NAME: usize = 100;

/// For the operation, from a terminal of the server: no route calls it. Nothing here erases a file: the
/// routines read them again and go on by their own rules.
pub struct LostFilesUseCase {
    pub files: Arc<dyn LostFileRepository>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub storage: Arc<dyn Storage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Whole,
    Missing,
    /// It is not the one that was copied.
    Changed,
    /// The storage did not answer, which is not a loss.
    Unread,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedFile {
    pub document_id: Uuid,
    pub outside: FileState,
    /// Never `Changed`: nobody kept what it was.
    pub original: FileState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedFiles {
    pub arrived_without: Option<usize>,
    pub files: Vec<CheckedFile>,
    pub losses: Vec<Loss>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LostFiles {
    These(Vec<Uuid>),
    /// All that were missing when the customer arrived.
    Arrived(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptLoss {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
    pub files: LostFiles,
    pub reason: LostReason,
    pub decided_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedLoss {
    pub ids: Vec<Uuid>,
    pub holds_from: OffsetDateTime,
    /// The decision stands without the e-mail too.
    pub was_told: bool,
}

pub(super) fn refused<T>(why: impl Into<String>) -> Result<T, UseCaseError> {
    Err(UseCaseError::Refused(why.into()))
}

pub(super) fn check_who_decided(name: &str) -> Result<&str, UseCaseError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return refused("say who decided, in up to 100 characters");
    }
    Ok(name)
}

/// After the decision is written, which stands without the e-mail too.
pub(super) async fn tell(
    mailer: &dyn WaitingMailer,
    departure_id: Uuid,
    of: LostBy,
    ids: Vec<Uuid>,
    now: OffsetDateTime,
) -> AcceptedLoss {
    let holds_from = original_term::loss_holds_from(now);
    tracing::info!(%departure_id, ?of, loss_ids = ?ids, "the operation goes on without files of who left");
    let email = LossEmail {
        departure_id,
        of,
        loss_ids: ids.clone(),
        holds_from,
    };
    let told = mailer.alert_of_loss(&email).await;
    if let Err(error) = &told {
        tracing::error!(%error, "the operation was not told of a loss");
    }
    AcceptedLoss {
        ids,
        holds_from,
        was_told: told.is_ok(),
    }
}

pub(super) async fn state(
    storage: &dyn Storage,
    folder: Uuid,
    file: Option<(&String, Option<&[u8]>)>,
) -> FileState {
    let Some((key, sha256)) = file else {
        return FileState::Missing;
    };
    match storage.read(folder, key).await {
        Err(error) => {
            tracing::error!(%error, "a file of who left could not be read");
            FileState::Unread
        }
        Ok(None) => FileState::Missing,
        Ok(Some(bytes)) => match sha256 {
            Some(sha256) if digest(&SHA256, &bytes).as_ref() != sha256 => FileState::Changed,
            _ => FileState::Whole,
        },
    }
}

impl LostFilesUseCase {
    pub async fn show(
        &self,
        departure_id: Uuid,
        contact_id: Uuid,
    ) -> Result<CheckedFiles, UseCaseError> {
        let found = self.read(departure_id, contact_id).await?;
        self.check(&found).await
    }

    pub async fn accept(
        &self,
        body: AcceptLoss,
        now: OffsetDateTime,
    ) -> Result<AcceptedLoss, UseCaseError> {
        let decided_by = check_who_decided(&body.decided_by)?;
        let seen = self.read(body.departure_id, body.contact_id).await?;
        // Before the lock: a slow storage would keep the customer locked.
        let checked = self.check(&seen).await?;
        let losses = match body.files {
            LostFiles::These(ids) => of_a_package(&checked, &ids, now)?,
            LostFiles::Arrived(files) => vec![of_who_arrived(&checked, files, now)?],
        };
        let is_of_these = |file: &&CheckedFile| {
            let mut ids = losses.iter().filter_map(|loss| loss.document_id);
            checked.arrived_without.is_some() || ids.any(|id| id == file.document_id)
        };
        for file in checked.files.iter().filter(is_of_these) {
            let id = file.document_id;
            match file.original {
                FileState::Unread => {
                    return refused(format!("the original of {id} could not be read, try later"));
                }
                FileState::Missing => {}
                _ if body.reason == LostReason::ByHand => {}
                _ => {
                    return refused(format!(
                        "the agency still has the original of {id}: copy it, or give it by hand"
                    ));
                }
            }
        }
        let accepted = self
            .files
            .accept(&seen, &losses, body.reason, decided_by)
            .await?;
        if !accepted {
            return refused("something changed meanwhile, run it again");
        }
        let ids = losses.iter().map(|loss| loss.id).collect();
        let of = LostBy::Customer(body.contact_id);
        Ok(tell(self.mailer.as_ref(), body.departure_id, of, ids, now).await)
    }

    pub async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError> {
        if self.files.undo(loss_id, now).await? {
            return Ok(());
        }
        refused("there is nothing to undo: it ended, or the agency already lost its copy")
    }

    async fn read(
        &self,
        departure_id: Uuid,
        contact_id: Uuid,
    ) -> Result<FilesOfWhoLeft, UseCaseError> {
        let found = self.files.read(departure_id, contact_id).await?;
        found.ok_or(UseCaseError::NotFound("package"))
    }

    async fn check(&self, seen: &FilesOfWhoLeft) -> Result<CheckedFiles, UseCaseError> {
        let mut files = Vec::with_capacity(seen.files.len());
        for file in &seen.files {
            files.push(self.check_file(seen, file).await);
        }
        Ok(CheckedFiles {
            arrived_without: seen.arrived_without,
            files,
            losses: seen.losses.clone(),
        })
    }

    async fn check_file(&self, seen: &FilesOfWhoLeft, file: &FileOfWhoLeft) -> CheckedFile {
        let storage = self.storage.as_ref();
        let outside = file.outside.as_ref();
        let outside = outside.map(|file| (&file.storage_key, Some(&file.sha256[..])));
        let original = file.original.as_ref().map(|key| (key, None));
        CheckedFile {
            document_id: file.document_id,
            outside: state(storage, seen.departed.departure_id, outside).await,
            original: state(storage, seen.departed.workspace_id, original).await,
        }
    }
}

fn of_a_package(
    checked: &CheckedFiles,
    ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<Loss>, UseCaseError> {
    if checked.arrived_without.is_some() {
        return refused("the customer already arrived: say how many files, with --arrived");
    }
    if ids.is_empty() || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return refused("give each file once");
    }
    let mut losses = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(file) = checked.files.iter().find(|file| file.document_id == *id) else {
            return refused(format!("{id} is not a file of this customer"));
        };
        let mut decided = checked.losses.iter();
        if decided.any(|loss| loss.document_id == Some(*id)) {
            return refused(format!("{id} was already decided"));
        }
        match file.outside {
            FileState::Missing | FileState::Changed => {}
            FileState::Whole => return refused(format!("{id} is there and whole")),
            FileState::Unread => {
                return refused(format!("{id} could not be read, which is not a loss"));
            }
        }
        losses.push(Loss {
            id: Uuid::now_v7(),
            document_id: Some(*id),
            files: 1,
            decided_at: now,
        });
    }
    Ok(losses)
}

/// Only what was not decided yet, so that a later loss is never covered by a file counted twice.
fn of_who_arrived(
    checked: &CheckedFiles,
    files: usize,
    now: OffsetDateTime,
) -> Result<Loss, UseCaseError> {
    let Some(missing) = checked.arrived_without else {
        return refused("the customer did not arrive: say which files, with --file");
    };
    if files != missing {
        return refused(format!("{missing} files were missing when they arrived"));
    }
    let decided: usize = checked.losses.iter().map(|loss| loss.files).sum();
    if missing <= decided {
        return refused("nothing is missing, or all of it was already decided");
    }
    Ok(Loss {
        id: Uuid::now_v7(),
        document_id: None,
        files: missing - decided,
        decided_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(arrived_without: Option<usize>, decided: &[usize]) -> CheckedFiles {
        let decided = decided.iter().map(|files| Loss {
            id: Uuid::now_v7(),
            document_id: None,
            files: *files,
            decided_at: OffsetDateTime::UNIX_EPOCH,
        });
        CheckedFiles {
            arrived_without,
            files: Vec::new(),
            losses: decided.collect(),
        }
    }

    #[test]
    fn who_arrived_adds_only_what_was_not_decided() {
        let now = OffsetDateTime::UNIX_EPOCH;
        let added = |missing, decided: &[usize], said| {
            let loss = of_who_arrived(&checked(missing, decided), said, now);
            loss.map(|loss| loss.files).ok()
        };
        assert_eq!(added(Some(2), &[], 2), Some(2));
        assert_eq!(added(Some(2), &[1], 2), Some(1));
        assert_eq!(added(Some(3), &[1, 1], 3), Some(1));
        assert_eq!(added(Some(2), &[1], 1), None, "not how many are missing");
        assert_eq!(added(Some(2), &[2], 2), None);
        assert_eq!(added(Some(0), &[], 0), None);
        assert_eq!(added(None, &[], 1), None, "still waiting");
    }

    #[test]
    fn only_a_file_that_is_not_there_is_decided_and_once() {
        let now = OffsetDateTime::UNIX_EPOCH;
        let states = [
            FileState::Missing,
            FileState::Changed,
            FileState::Whole,
            FileState::Unread,
        ];
        let mut package = checked(None, &[]);
        package.files = states
            .iter()
            .map(|outside| CheckedFile {
                document_id: Uuid::now_v7(),
                outside: *outside,
                original: FileState::Missing,
            })
            .collect();
        let ids: Vec<Uuid> = package.files.iter().map(|file| file.document_id).collect();
        let losses = of_a_package(&package, &ids[..2], now).unwrap();
        assert_eq!(losses.len(), 2);
        for wrong in [
            &[ids[2]][..],
            &[ids[3]],
            &[ids[0], ids[0]],
            &[ids[0], ids[2]],
            &[Uuid::now_v7()],
            &[],
        ] {
            assert!(of_a_package(&package, wrong, now).is_err(), "{wrong:?}");
        }
        package.losses = losses;
        assert!(of_a_package(&package, &ids[..1], now).is_err());
        package.arrived_without = Some(1);
        package.losses.clear();
        assert!(of_a_package(&package, &ids[..1], now).is_err());
    }
}
