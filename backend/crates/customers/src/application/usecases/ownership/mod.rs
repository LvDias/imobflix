pub mod answer_request;
pub mod assign;
pub mod list_requests;
pub mod list_reviews;
pub mod request;
pub mod restore_data;
pub mod review;

use shared_kernel::{Actor, UseCaseError};

use crate::application::scope::READ_ALL_PERMISSION;

fn authorize_agency_manager(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(READ_ALL_PERMISSION)?;
    actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    Ok(())
}
