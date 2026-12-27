use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::enterprise::entities::creci_check::CreciCheckAnswer;

/// What `AuthContext::creci_check` answers. An error until part A writes it: none of the three answers may be
/// invented, and who asks refuses on an error.
pub async fn answer(_: &PgPool, _: Uuid) -> Result<CreciCheckAnswer, UseCaseError> {
    Err(UseCaseError::Internal(
        "the check of a CRECI is not written yet".into(),
    ))
}
