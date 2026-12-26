pub mod list;
pub mod list_members;
pub mod list_starting_categories;
pub mod register;
pub mod remove;
pub mod update;

use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::AuditField;
use crate::application::book_access::{ACCESS_PERMISSION, MANAGE_PERMISSION};
use crate::enterprise::entities::Book;

fn require_owner(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(ACCESS_PERMISSION)?;
    actor.require(MANAGE_PERMISSION)
}

fn audit_fields(book: &Book) -> Vec<AuditField> {
    vec![
        AuditField::private("name", book.name()),
        AuditField::shown("kind", book.kind().as_str()),
    ]
}
