pub mod accept;
pub mod choose;
pub mod choose_personal_books;
pub mod get;
#[cfg(test)]
mod scene;

use shared_kernel::UseCaseError;

use crate::enterprise::entities::TEXT_VERSION;

fn require_current_text(text_version: i16) -> Result<(), UseCaseError> {
    if text_version == TEXT_VERSION {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("assistant text".into()))
    }
}
