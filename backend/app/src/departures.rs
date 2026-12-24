use customers::{Leaving, Member};
use shared_kernel::{Actor, Encryption, UseCaseError};
use sqlx::{PgConnection, PgPool};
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
    let leaver = find(&mut tx, actor, member_id).await?;
    if !leaver.is_active {
        return Err(UseCaseError::NotFound("member"));
    }
    customers::hold_for_departure(&mut tx, actor, &leaver).await?;
    auth::end_membership(&mut tx, actor, member_id, &ManagersOfAccount).await?;
    // Again: the role may have changed while the locks were awaited.
    let member = find(&mut tx, actor, member_id).await?;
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

async fn find(
    conn: &mut PgConnection,
    actor: &Actor,
    member_id: Uuid,
) -> Result<Member, UseCaseError> {
    members::list(conn, actor.workspace_id())
        .await?
        .into_iter()
        .find(|member| member.id == member_id)
        .ok_or(UseCaseError::NotFound("member"))
}
