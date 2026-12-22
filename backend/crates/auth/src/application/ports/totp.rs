use shared_kernel::UseCaseError;
use time::OffsetDateTime;

pub trait Totp: Send + Sync {
    fn generate_secret(&self) -> Result<String, UseCaseError>;

    fn matching_step(
        &self,
        secret: &str,
        code: &str,
        now: OffsetDateTime,
    ) -> Result<Option<i64>, UseCaseError>;
}
