use shared_kernel::{Actor, Channel, UseCaseError, clock, outbox};
use sqlx::{Connection, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::hold_people;
use crate::application::audit::contact_anonymized;
use crate::application::ports::AccountPeople;
use crate::application::repositories::traits::{
    CustomerRequestAnswer, Departed, Erased, KeptByRental, PropertyToCopy, ShownToErase,
};
use crate::enterprise::entities::{ErasureTarget, OwnerNoticeKind, reminds_questions_told_until};
use crate::enterprise::value_objects::retention;
use crate::infra::database::OwnedProperties;
use crate::infra::database::confirmed_erasures;
use crate::infra::database::erasure::{
    Cause, Closings, Reach, Rented, deals_of, erase, erase_package, erase_what_may_be_of,
    last_closing, lock_deals, lock_deals_of_person, rented,
};
use crate::infra::database::owner_notices::tell_member;
use crate::infra::database::postgres_erasure_request_repository::seen_items;
use crate::infra::database::postgres_property_copy_repository::who_goes;

/// What became of the copy of the agency.
pub enum Taken<T> {
    Erased(T),
    /// A closed deal or a rental keeps it, a property needs it, or the package was not checked yet.
    Kept,
    /// More would leave of the properties than was confirmed.
    NotConfirmed,
}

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
    confirmed_erasures::replace(conn, workspace_id, contact_id, &items).await?;
    forget_that_it_was_told(conn, workspace_id, contact_id).await
}

/// What changes from now on is told at once, and nobody has to stay to answer.
pub async fn forget_that_it_was_told(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.departure_contacts SET items_told_on = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 AND items_told_on IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Owner and admin, again every few days. Who left never learns that anything waits. The caller called `hold`.
pub async fn ask_to_confirm_again(
    conn: &mut PgConnection,
    departed: Departed,
    asked_by: Uuid,
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Departed {
        workspace_id,
        departure_id,
        contact_id,
    } = departed;
    let broker: Option<Uuid> = sqlx::query_scalar(
        "UPDATE customers.departure_contacts l SET items_told_on = $4 FROM customers.departures e \
         WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = $3 AND e.id = l.departure_id \
         AND (l.items_told_on IS NULL OR l.items_told_on <= $5) RETURNING e.member_id",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .bind(clock::business_date(now))
    .bind(reminds_questions_told_until(now))
    .fetch_optional(&mut *conn)
    .await?;
    let Some(broker) = broker else {
        return Ok(());
    };
    let about = (OwnerNoticeKind::ErasureItems, None);
    for member_id in people.who_answers(broker, asked_by) {
        tell_member(conn, workspace_id, contact_id, member_id, about, now).await?;
    }
    Ok(())
}

/// With the files to delete. The routine tries again while the agency cannot lose its copy.
pub async fn erase_copy(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    (request_id, recorded_by): (Uuid, Uuid),
    now: OffsetDateTime,
) -> Result<Taken<Vec<String>>, UseCaseError> {
    let taken = take_copy(conn, properties, departed, recorded_by, now).await?;
    if !matches!(taken, Taken::Erased(_)) {
        return Ok(taken);
    }
    sqlx::query("UPDATE customers.departure_requests SET copy_erased_at = $2 WHERE id = $1")
        .bind(request_id)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(taken)
}

/// The agency loses its own copy, and what waits for the broker stays. What was already erased stays erased, so
/// the caller commits also when it is kept or not confirmed. The caller called `hold`.
pub async fn take_copy(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    recorded_by: Uuid,
    now: OffsetDateTime,
) -> Result<Taken<Vec<String>>, UseCaseError> {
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
    let is_there = is_there(conn, workspace_id, contact_id).await?;
    let taken = if !is_checked
        || is_waiting_for_a_copy(conn, properties, workspace_id, contact_id).await?
    {
        Taken::Kept
    } else if is_there {
        erase_original(conn, properties, departed, now).await?
    } else {
        erase_what_the_term_left(conn, properties, departed, now).await?
    };
    if let Taken::NotConfirmed = taken {
        return Ok(Taken::NotConfirmed);
    }
    // Nothing waits for an answer any more.
    forget_that_it_was_told(conn, workspace_id, contact_id).await?;
    let Taken::Erased(erased) = taken else {
        return Ok(Taken::Kept);
    };
    let is_anything_gone =
        is_there || !erased.property_ids.is_empty() || !erased.authorization_ids.is_empty();
    if is_anything_gone {
        // In the name of who recorded the request, now or later: the time says nothing of the broker.
        let actor = Actor::new(recorded_by, workspace_id, Vec::new(), Channel::System);
        outbox::publish(conn, &contact_anonymized(&actor, contact_id, &erased)?).await?;
    }
    Ok(Taken::Erased(erased.storage_keys))
}

/// What the agency reads: only the routine changes it, and not an answer about another person of the property.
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
    let copies = copies_that_hold(conn, properties, workspace_id, contact_id).await?;
    Ok(!copies.is_empty())
}

/// What the routine decides by: a property whose owners all left and were erased by who left is never copied, so it
/// holds nobody else in it. While one of them did not leave yet, the copy still comes with whoever is in it.
pub async fn is_waiting_for_a_copy(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<bool, UseCaseError> {
    for property in copies_that_hold(conn, properties, workspace_id, contact_id).await? {
        let people = properties.people_to_copy(conn, &property).await?;
        if has_owner_to_leave(conn, &property, &people).await?
            || who_goes(conn, &property, &people).await?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn has_owner_to_leave(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    people: &[(Uuid, bool)],
) -> Result<bool, UseCaseError> {
    let owners = people.iter().filter(|(_, is_owner)| *is_owner);
    let owners: Vec<Uuid> = owners.map(|(id, _)| *id).collect();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM unnest($3::uuid[]) AS owner (id) \
         WHERE NOT EXISTS (SELECT FROM customers.departure_contacts l WHERE l.workspace_id = $1 \
         AND l.departure_id = $2 AND l.contact_id = owner.id AND l.left_at IS NOT NULL))",
    )
    .bind(property.workspace_id)
    .bind(property.departure_id)
    .bind(owners)
    .fetch_one(conn)
    .await?)
}

async fn copies_that_hold(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PropertyToCopy>, UseCaseError> {
    let is_erased_by_both: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE workspace_id = $1 AND contact_id = $2 \
         AND kind = 'erasure' AND block IS NULL AND document_id IS NULL AND answer = 'done')",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    if is_erased_by_both {
        return Ok(Vec::new());
    }
    properties
        .list_only_copies(conn, workspace_id, contact_id)
        .await
}

/// The term erased the copy, and left what may be of them with the other customers of their deals, and
/// the properties with the agency. A property of theirs that was sold or rented keeps it.
async fn erase_what_the_term_left(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Taken<Erased>, UseCaseError> {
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
        return Ok(Taken::Kept);
    }
    let confirmed = confirmed_erasures::of(conn, workspace_id, contact_id).await?;
    let mut erasing = conn.begin().await?;
    let gone = properties
        .erase_owner(&mut erasing, workspace_id, contact_id, now)
        .await?;
    let erased = Erased {
        property_ids: gone.ids,
        authorization_ids: gone.authorization_ids,
        rental_file_ids: gone.rental_file_ids,
        storage_keys: gone.storage_keys,
        ..Erased::default()
    };
    if erased.require_shown(&confirmed).is_err() {
        erasing.rollback().await?;
        return Ok(Taken::NotConfirmed);
    }
    confirmed_erasures::delete(&mut erasing, workspace_id, contact_id).await?;
    erasing.commit().await?;
    Ok(Taken::Erased(erased))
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
    Ok(keeps(&rented, now)
        || is_kept_by_a_deal(conn, workspace_id, contact_id, deal_ids, now).await?)
}

fn keeps(rented: &Rented, now: OffsetDateTime) -> bool {
    rented.refusal.is_some() || is_within_the_term(rented.ended_on, now)
}

/// By a rental of a property that stays, or that already arrived there: one of what is on the way also keeps what
/// waits, and the copy is still made. Only to show: it holds no property.
pub async fn is_kept_by_a_rental_that_stays(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let on_the_way = kept_by_rental(conn, properties, departed, now).await?;
    if on_the_way.is_some() {
        return Ok(false);
    }
    let (workspace_id, contact_id) = (departed.workspace_id, departed.contact_id);
    let rented = rented(conn, properties, workspace_id, contact_id, now).await?;
    Ok(keeps(&rented, now))
}

/// Closed in the last 5 years, also one that only sold a property of theirs. `deal_ids` are from `deals_of`.
pub async fn is_kept_by_a_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    deal_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let closed_on = last_closing(conn, workspace_id, contact_id, deal_ids, Closings::Every).await?;
    Ok(is_within_the_term(closed_on, now))
}

fn is_within_the_term(ended_on: Option<Date>, now: OffsetDateTime) -> bool {
    ended_on.is_some_and(|day| clock::business_date(now) < retention::may_erase_from(day))
}

/// A closed deal or a rental may still keep it.
async fn erase_original(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Taken<Erased>, UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    let deal_ids = lock_deals(conn, workspace_id, contact_id).await?;
    if is_kept(conn, properties, departed, &deal_ids, now).await? {
        return Ok(Taken::Kept);
    }
    let cause = Cause::Request {
        reach: Reach::OnlyTheAgency,
        knows_already: &[],
    };
    let confirmed = confirmed_erasures::of(conn, workspace_id, contact_id).await?;
    let mut erasing = conn.begin().await?;
    let erased = erase(
        &mut erasing,
        properties,
        workspace_id,
        contact_id,
        &deal_ids,
        cause,
        now,
    )
    .await?;
    if erased.require_shown(&confirmed).is_err() {
        erasing.rollback().await?;
        return Ok(Taken::NotConfirmed);
    }
    erasing.commit().await?;
    Ok(Taken::Erased(erased))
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

/// Whether a rental keeps the customer in what waits for the broker: the same rule and the same term as in the
/// agency, and it did not begin again.
pub async fn kept_by_rental(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Option<KeptByRental>, UseCaseError> {
    let rentals = properties.rentals_on_the_way(conn, departed).await?;
    if rentals.has_one_in_force {
        return Ok(Some(KeptByRental::InForce));
    }
    let until = rentals.ended_on.map(retention::may_erase_from);
    let until = until.filter(|until| clock::business_date(now) < *until);
    Ok(until.map(KeptByRental::Until))
}

/// What waits for the broker is erased, also from the properties that wait, and the customer never arrives: without a
/// package yet, an empty one takes its place, so that no copy is made any more. Nothing is erased while a rental keeps
/// it, as the answer says, and the routine comes back. Its files go with the cleanup of the packages. The
/// caller called `hold`.
pub async fn erase_what_waits(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    answer: CustomerRequestAnswer,
    now: OffsetDateTime,
) -> Result<Option<KeptByRental>, UseCaseError> {
    let kept = kept_by_rental(conn, properties, departed, now).await?;
    if kept.is_some() {
        return Ok(kept);
    }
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
    erase_package(conn, departed.workspace_id, departed.contact_id, now).await?;
    // Nobody said yes about the only owner: what becomes of the property is not decided [to confirm].
    let keeps_theirs = answer != CustomerRequestAnswer::Done;
    properties
        .erase_from_packages(conn, departed, keeps_theirs, now)
        .await?;
    Ok(None)
}
