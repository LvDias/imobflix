use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::pending_flow::SECOND_STEP;
use crate::application::ports::{HashPurpose, Secrets};
use crate::enterprise::entities::User;

const CHECKED_PASSWORD: HashPurpose<'static> = HashPurpose::Flow("second_step_password");

pub fn issue(secrets: &dyn Secrets, user: &User, now: OffsetDateTime) -> String {
    let token = SECOND_STEP.issue(secrets, user.id(), now);
    let proof = secrets.hash(CHECKED_PASSWORD, &bound(&token, user));
    format!("{token}.{proof}")
}

pub fn read(secrets: &dyn Secrets, value: &str, now: OffsetDateTime) -> Result<Uuid, UseCaseError> {
    let (token, _) = value.rsplit_once('.').ok_or(UseCaseError::Unauthorized)?;
    SECOND_STEP.read(secrets, token, now)
}

pub fn is_bound_to(secrets: &dyn Secrets, value: &str, user: &User) -> bool {
    value
        .rsplit_once('.')
        .is_some_and(|(token, proof)| secrets.verify(CHECKED_PASSWORD, &bound(token, user), proof))
}

fn bound(token: &str, user: &User) -> String {
    format!("{token}:{}", user.password_hash())
}
