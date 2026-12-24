use customers::{Leaving, Member};
use shared_kernel::{Actor, Encryption, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::members::{self, ManagersOfAccount};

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
    let active: Vec<Member> = members::list(&mut tx, actor.workspace_id())
        .await?
        .into_iter()
        .filter(|member| member.is_active)
        .collect();
    let leaver = active
        .iter()
        .find(|member| member.id == member_id)
        .ok_or(UseCaseError::NotFound("member"))?;
    // Nobody else may hold the customers of a colleague. `end_membership` checks again, under lock.
    let is_manager = active
        .iter()
        .any(|member| member.user_id == actor.user_id() && member.sees_all_customers);
    if leaver.user_id != actor.user_id() && !is_manager {
        return Err(UseCaseError::Forbidden);
    }
    customers::hold_for_departure(&mut tx, actor, leaver).await?;
    auth::end_membership(&mut tx, actor, member_id, &ManagersOfAccount).await?;
    // Again: the role may have changed while the locks were awaited.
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
