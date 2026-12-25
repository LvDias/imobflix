use auth::{AuthContext, ConfirmedIdentity, EndedMembership, Role};
use customers::{Leaving, Member};
use shared_kernel::{Actor, Encryption, SignedInUser, UseCaseError, clock};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::members::{self, ManagersOfAccount};
use crate::owned_properties::PropertiesOfCustomers;

const NOT_YET: &str = "Ainda não é possível remover pessoas de uma imobiliária.";

pub struct StartDeparture {
    pub pool: PgPool,
    pub encryption: Encryption,
    pub auth: AuthContext,
}

pub struct StartDepartureRequest {
    pub member_id: Option<Uuid>,
    pub version: String,
    pub current_password: String,
    pub code: Option<String>,
    pub ip_subject: String,
}

impl StartDeparture {
    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: StartDepartureRequest,
    ) -> Result<Uuid, UseCaseError> {
        actor.require_change()?;
        let own_id = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        if !self.auth.departures_enabled() {
            return Err(UseCaseError::Refused(NOT_YET.into()));
        }
        let member_id = request.member_id.unwrap_or(own_id);
        let role = {
            let mut conn = self.pool.acquire().await?;
            auth::may_end_membership(&mut conn, actor, member_id).await?
        };
        let now = clock::now();
        self.auth.count_departure(signed_in.user_id, now).await?;
        let (password, code) = (&request.current_password, request.code.as_deref());
        // The hash is slow on purpose: it is made before any lock.
        let identity = self
            .auth
            .confirm_identity(signed_in, password, code, &request.ip_subject, now)
            .await?;
        let removed_by = (member_id != own_id && role == Role::Admin).then_some(own_id);
        let ended = self
            .end(actor, member_id, &request.version, &identity, removed_by)
            .await;
        self.auth.finish_identity(identity, ended, now).await
    }

    /// `removed_by` is an admin, who may remove only so many in a day.
    async fn end(
        &self,
        actor: &Actor,
        member_id: Uuid,
        version: &str,
        identity: &ConfirmedIdentity,
        removed_by: Option<Uuid>,
    ) -> Result<Uuid, UseCaseError> {
        let removal = match removed_by {
            Some(admin) => Some(self.auth.reserve_removal(admin, clock::now()).await?),
            None => None,
        };
        let ended = self.commit(actor, member_id, version, identity).await;
        if ended.is_err()
            && let Some(removal) = removal
            && let Err(error) = self.auth.rate_limiter().release(removal).await
        {
            tracing::error!(%error, "a removal that did not happen still counts");
        }
        ended
    }

    async fn commit(
        &self,
        actor: &Actor,
        member_id: Uuid,
        version: &str,
        identity: &ConfirmedIdentity,
    ) -> Result<Uuid, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // Whoever holds a customer, sending a file for instance, must not queue the agency behind this.
        // And with thousands of customers Postgres takes longer to compile the queries than to run them.
        for setting in ["SET LOCAL lock_timeout = '5s'", "SET LOCAL jit = off"] {
            sqlx::query(setting).execute(&mut *tx).await?;
        }
        let departure_id = depart(&mut tx, &self.encryption, actor, member_id, version).await?;
        auth::spend_identity(&mut tx, identity, clock::now()).await?;
        tx.commit().await?;
        Ok(departure_id)
    }
}

/// The only write that crosses two modules in one transaction (ADR 0003). Every other one goes
/// through an event.
pub async fn depart(
    conn: &mut PgConnection,
    encryption: &Encryption,
    actor: &Actor,
    member_id: Uuid,
    version: &str,
) -> Result<Uuid, UseCaseError> {
    let active: Vec<Member> = members::list(&mut *conn, actor.workspace_id())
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
    let properties = PropertiesOfCustomers {
        encryption: encryption.clone(),
        photo_space: None,
    };
    customers::hold_for_departure(&mut *conn, actor, leaver, &properties).await?;
    auth::end_membership(&mut *conn, actor, member_id, &ManagersOfAccount).await?;
    // Again: the role may have changed while the locks were awaited.
    let member = members::list(&mut *conn, actor.workspace_id())
        .await?
        .into_iter()
        .find(|member| member.id == member_id)
        .ok_or(UseCaseError::NotFound("member"))?;
    let hold_days =
        members::accepted_hold_days(&mut *conn, actor.workspace_id(), member_id).await?;
    let leaving = Leaving {
        properties: &properties,
        actor,
        member: &member,
        hold_days,
        version,
    };
    let departure_id = customers::depart(&mut *conn, encryption, leaving).await?;
    let ended = EndedMembership {
        departure_id,
        member_id,
        ended_by_member_id: actor.agency_member_id().ok_or(UseCaseError::Forbidden)?,
    };
    auth::tell_of_departure(conn, actor.workspace_id(), ended, clock::now()).await?;
    Ok(departure_id)
}
