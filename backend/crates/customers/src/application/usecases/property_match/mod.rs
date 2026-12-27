pub mod get_search;
pub mod list_contacts;
pub mod list_properties;
pub mod save_search;

use shared_kernel::{Actor, UseCaseError};

use crate::application::ports::PropertyDirectory;

/// In an account whose properties are closed there is nothing to compare with, and the routes do not exist.
fn require_properties(
    directory: &dyn PropertyDirectory,
    actor: &Actor,
) -> Result<(), UseCaseError> {
    if directory.has_properties(actor) {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("property"))
    }
}

#[cfg(test)]
mod tests;
