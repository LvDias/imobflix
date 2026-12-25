pub mod answer;
pub mod answer_closing;
pub mod items;
pub mod list;
pub mod open_document;
pub mod request;
pub mod send_emails;
pub mod settle;
pub mod to_answer;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Actor, Channel, Storage, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ErasureAttachment;
use crate::enterprise::value_objects::UploadedFile;

pub const FOLDER: &str = "erasure-requests";
const MAX_REASON: usize = 500;

fn authorize_manager(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("customer:manage")?;
    authorize_member(actor)
}

fn authorize_member(actor: &Actor) -> Result<(), UseCaseError> {
    actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    Ok(())
}

/// A file whose request is refused afterwards belongs to nobody, and the cleanup deletes it.
async fn store(
    storage: &dyn Storage,
    workspace_id: Uuid,
    bytes: Vec<u8>,
) -> Result<ErasureAttachment, UseCaseError> {
    let file = UploadedFile::parse(bytes)?;
    let file_type = file.file_type();
    let storage_key = format!("{FOLDER}/{}.{}", Uuid::now_v7(), file_type.extension());
    let bytes = file.into_bytes();
    let mut sha256 = [0; 32];
    sha256.copy_from_slice(digest(&SHA256, &bytes).as_ref());
    storage
        .put(workspace_id, &storage_key, bytes, file_type.as_str())
        .await?;
    Ok(ErasureAttachment {
        storage_key,
        sha256,
    })
}
