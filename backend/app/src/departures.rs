use customers::Leaving;
use shared_kernel::{Actor, Encryption, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::members;

/// The only write that crosses two modules in one transaction (ADR 0003). Every other one goes
/// through an event.
pub async fn depart(
    pool: &PgPool,
    encryption: &Encryption,
    actor: &Actor,
    member_id: Uuid,
    version: &str,
) -> Result<(), UseCaseError> {
    let mut tx = pool.begin().await?;
    auth::end_membership(&mut tx, actor, member_id).await?;
    let member = members::list(&mut tx, actor.workspace_id())
        .await?
        .into_iter()
        .find(|member| member.id == member_id)
        .ok_or(UseCaseError::NotFound("member"))?;
    let hold_days = members::accepted_hold_days(&mut tx, actor.workspace_id(), member_id).await?;
    let leaving = Leaving {
        actor,
        member: &member,
        hold_days,
        version,
    };
    customers::depart(&mut tx, encryption, leaving).await?;
    tx.commit().await?;
    Ok(())
}
