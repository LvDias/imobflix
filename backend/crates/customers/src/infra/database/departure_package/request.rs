use shared_kernel::{Actor, Channel, UseCaseError, clock, outbox};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::hold_people;
use crate::application::audit::contact_anonymized;
use crate::application::repositories::traits::{Departed, Erased, ShownToErase};
use crate::enterprise::entities::ErasureTarget;
use crate::enterprise::value_objects::retention;
use crate::infra::database::OwnedProperties;
use crate::infra::database::confirmed_erasures;
use crate::infra::database::erasure::{
    Cause, Closings, Reach, deals_of, erase, erase_package, erase_what_may_be_of, last_closing,
    lock_deals, lock_deals_of_person, rented,
};
use crate::infra::database::postgres_erasure_request_repository::seen_items;

/// In the order of an arrival and of a copy, which wait here. Whether the customer already arrived.
pub async fn hold(conn: &mut PgConnection, departed: Departed) -> Result<bool, UseCaseError> {
    hold_people(conn, departed).await?;
    let has_arrived: Option<bool> = sqlx::query_scalar(
        "SELECT arrived_at IS NOT NULL FROM customers.departure_packages \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3 FOR UPDATE",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_optional(conn)
    .await?;
    Ok(has_arrived.unwrap_or(false))
}

async fn is_there(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.contacts \
         WHERE workspace_id = $1 AND id = $2 AND anonymized_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(conn)
    .await?)
}

/// 409 when more would leave of the properties than who asks saw. What leaves is kept until the copy goes. The
/// caller called `hold`, and the deals and the properties stay locked for `take_copy`, in its order.
pub async fn confirm_items(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    shown: &ShownToErase,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    if is_there(conn, workspace_id, contact_id).await? {
        lock_deals(conn, workspace_id, contact_id).await?;
    } else {
        lock_deals_of_person(conn, workspace_id, contact_id).await?;
    }
    properties.lock(conn, workspace_id, contact_id).await?;
    let today = clock::business_date(now);
    let items = seen_items(conn, properties, workspace_id, contact_id, shown, today).await?;
    confirmed_erasures::replace(conn, workspace_id, contact_id, &items).await
}

/// Answers the files to delete. The routine tries again while the agency cannot lose its copy.
pub async fn erase_copy(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    (request_id, recorded_by): (Uuid, Uuid),
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let Some(storage_keys) = take_copy(conn, properties, departed, recorded_by, now).await? else {
        return Ok(Vec::new());
    };
    sqlx::query("UPDATE customers.departure_requests SET copy_erased_at = $2 WHERE id = $1")
        .bind(request_id)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(storage_keys)
}

/// The agency loses its own copy, and what waits for the broker stays. None: a closed deal keeps it, or
/// the package was not checked yet, when this is all there is. What was already erased stays erased, so
/// the caller commits also then. The caller called `hold`.
pub async fn take_copy(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    recorded_by: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Vec<String>>, UseCaseError> {
    let Departed {
        workspace_id,
        departure_id,
        contact_id,
    } = departed;
    let is_checked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_packages \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3)",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    if !is_checked {
        return Ok(None);
    }
    if waits_for_a_property(conn, properties, workspace_id, contact_id).await? {
        return Ok(None);
    }
    let is_there = is_there(conn, workspace_id, contact_id).await?;
    let erased = if is_there {
        erase_original(conn, properties, departed, now).await?
    } else {
        erase_what_the_term_left(conn, properties, departed, now).await?
    };
    let Some(erased) = erased else {
        return Ok(None);
    };
    let is_anything_gone =
        is_there || !erased.property_ids.is_empty() || !erased.authorization_ids.is_empty();
    if is_anything_gone {
        // In the name of who recorded the request, now or later: the time says nothing of the broker.
        let actor = Actor::new(recorded_by, workspace_id, Vec::new(), Channel::System);
        outbox::publish(conn, &contact_anonymized(&actor, contact_id, &erased)?).await?;
    }
    Ok(Some(erased.storage_keys))
}

/// A property of the broker names the person, and the one of the agency is its only copy: erasing them now would
/// destroy what is not of the agency. Unless who left said that they erase the person too. It is safe only because a
/// property of the broker has nobody but customers they brought: with one of the agency in it, the broker would keep
/// the agency from erasing its own customer.
pub async fn waits_for_a_property(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    let is_erased_by_both: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE workspace_id = $1 AND contact_id = $2 \
         AND kind = 'erasure' AND block IS NULL AND document_id IS NULL AND answer = 'done')",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(!is_erased_by_both
        && properties
            .is_in_the_only_copy(conn, workspace_id, contact_id)
            .await?)
}

/// The term erased the copy, and left what may be of them with the other customers of their deals, and
/// the properties with the agency. None: a property of theirs that was sold or rented keeps it.
async fn erase_what_the_term_left(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Option<Erased>, UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    lock_deals_of_person(conn, workspace_id, contact_id).await?;
    erase_what_may_be_of(conn, workspace_id, contact_id).await?;
    // Not the locked ones, which are also the ones they were taken out of.
    let deal_ids = deals_of(conn, workspace_id, contact_id).await?;
    if is_kept(conn, properties, departed, &deal_ids, now).await? {
        return Ok(None);
    }
    let gone = properties
        .erase_owner(&mut *conn, workspace_id, contact_id, now)
        .await?;
    confirmed_erasures::delete(conn, workspace_id, contact_id).await?;
    Ok(Some(Erased {
        property_ids: gone.ids,
        authorization_ids: gone.authorization_ids,
        rental_file_ids: gone.rental_file_ids,
        storage_keys: gone.storage_keys,
        ..Erased::default()
    }))
}

/// By a deal closed in the last 5 years, or a rental in force or ended in them. The caller holds the
/// customer and the deals.
pub async fn is_kept(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    deal_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    properties.lock(conn, workspace_id, contact_id).await?;
    let rented = rented(conn, properties, workspace_id, contact_id, now).await?;
    if rented.refusal.is_some() {
        return Ok(true);
    }
    let of_deals = last_closing(conn, workspace_id, contact_id, deal_ids, Closings::Every).await?;
    let closed_on = of_deals.max(rented.ended_on);
    Ok(closed_on.is_some_and(|day| clock::business_date(now) < retention::may_erase_from(day)))
}

/// None: a closed deal or a rental still keeps it.
async fn erase_original(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Option<Erased>, UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    let deal_ids = lock_deals(conn, workspace_id, contact_id).await?;
    if is_kept(conn, properties, departed, &deal_ids, now).await? {
        return Ok(None);
    }
    let cause = Cause::Request {
        reach: Reach::OnlyTheAgency,
        knows_already: &[],
    };
    let erased = erase(
        conn,
        properties,
        workspace_id,
        contact_id,
        &deal_ids,
        cause,
        now,
    )
    .await?;
    Ok(Some(erased))
}

/// One item leaves what waits, also before the copy, which then never has it. A whole customer is
/// `erase_what_waits`. The caller called `hold`, or holds the customer.
pub async fn erase_item_that_waits(
    conn: &mut PgConnection,
    departed: Departed,
    target: ErasureTarget,
) -> Result<(), UseCaseError> {
    let (lists, block, document_id) = match target {
        ErasureTarget::Contact => {
            return Err(UseCaseError::Internal(
                "a whole customer is not one item".into(),
            ));
        }
        ErasureTarget::Block(block) => (
            [
                "DELETE FROM customers.departure_fields WHERE workspace_id = $1 AND departure_id = $2 \
                 AND contact_id = $3 AND block = $4 AND $5::uuid IS NULL",
                "DELETE FROM customers.departure_package_fields f USING customers.departure_packages p \
                 WHERE p.workspace_id = $1 AND p.departure_id = $2 AND p.contact_id = $3 \
                 AND f.package_id = p.id AND f.block = $4 AND $5::uuid IS NULL",
            ],
            Some(block.as_str()),
            None,
        ),
        // Also when it is going with another customer of the same departure.
        ErasureTarget::File(id) => (
            [
                "DELETE FROM customers.departure_files WHERE workspace_id = $1 AND departure_id = $2 \
                 AND $3::uuid IS NOT NULL AND $4::text IS NULL AND document_id = $5",
                "DELETE FROM customers.departure_package_files f USING customers.departure_packages p \
                 WHERE p.workspace_id = $1 AND p.departure_id = $2 AND $3::uuid IS NOT NULL \
                 AND f.package_id = p.id AND $4::text IS NULL AND f.document_id = $5",
            ],
            None,
            Some(id),
        ),
    };
    for sql in lists {
        sqlx::query(sql)
            .bind(departed.workspace_id)
            .bind(departed.departure_id)
            .bind(departed.contact_id)
            .bind(block)
            .bind(document_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// What waits for the broker is erased, and the customer never arrives: without a package yet, an empty
/// one takes its place, so that no copy is made any more. The caller called `hold`.
pub async fn erase_what_waits(
    conn: &mut PgConnection,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at) \
         VALUES ($1, $2, $3, $4, $5, $5) ON CONFLICT (departure_id, contact_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    erase_package(conn, departed.workspace_id, departed.contact_id, now).await
}
