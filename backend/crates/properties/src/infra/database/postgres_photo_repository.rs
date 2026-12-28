mod logo;

use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::photo_row::{COLUMNS, PhotoRow};
use super::seen_by::{bind_seen, seen as seen_by};
use super::site_listing_copy;
use super::write_door::{WriteDoor, lock_property};
use crate::application::ports::{PhotoSpace, PreparedVersion};
use crate::application::repositories::traits::{
    LogoProgress, PhotoAlbum, PhotoLogoChange, PhotoLogoVersions, PhotoOrder, PhotoRepository,
    PhotosWaiting, Recorded, Registered, TakenPhoto, WaitingReason,
};
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::{Photo, PhotoLogo, PhotoPlace, placed};
use crate::enterprise::value_objects::{MAX_VERSIONS_BYTES, PhotoKind, PhotoOwner};

pub struct PostgresPhotoRepository {
    pool: PgPool,
    door: WriteDoor,
    space: PhotoSpace,
}

impl PostgresPhotoRepository {
    pub fn new(door: impl Into<WriteDoor>, space: PhotoSpace) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            space,
        }
    }
}

/// The table and the column of who has the photo.
fn names(kind: PhotoKind) -> (&'static str, &'static str) {
    match kind {
        PhotoKind::Property => ("properties.properties", "property_id"),
        PhotoKind::Development => ("properties.developments", "development_id"),
        PhotoKind::FloorPlan => ("properties.floor_plans", "floor_plan_id"),
    }
}

fn takes_no_photos(kind: PhotoKind) -> UseCaseError {
    let message = match kind {
        PhotoKind::Property => {
            "Este imóvel foi removido ou ficou sem os dados do proprietário e não recebe mais fotos."
        }
        PhotoKind::Development => "Este empreendimento foi removido e não recebe mais imagens.",
        PhotoKind::FloorPlan => "Esta planta foi removida e não recebe mais imagens.",
    };
    UseCaseError::Refused(message.into())
}

/// Every write of a photo waits here, and so does the removal of what has it. Gives the version
/// of the photos.
async fn lock_owner(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    owner: PhotoOwner,
) -> Result<i64, UseCaseError> {
    let PhotoOwner::Property(id) = owner else {
        return lock_owner_for_job(conn, writer.actor.workspace_id(), owner).await;
    };
    let held = lock_property(conn, writer, id).await?;
    match held.is_closed {
        true => Err(takes_no_photos(PhotoKind::Property)),
        false => Ok(held.photos_version),
    }
}

/// Without anybody who writes. A person goes through `lock_owner`, that asks whether they still may. It also
/// finishes a photo of a property that left with its broker, where nobody writes any more.
pub(super) async fn lock_owner_for_job(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
) -> Result<i64, UseCaseError> {
    let found: Option<(i64, bool)> = match owner {
        PhotoOwner::Property(id) => {
            sqlx::query_as(
                "SELECT photos_version, deleted_at IS NOT NULL OR anonymized_at IS NOT NULL \
                 FROM properties.properties WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(conn)
            .await?
        }
        PhotoOwner::Development(id) => lock_development(conn, workspace_id, id).await?,
        PhotoOwner::FloorPlan { development_id, id } => {
            match lock_development(conn, workspace_id, development_id).await? {
                Some((_, false)) => {}
                Some((_, true)) => return Err(takes_no_photos(PhotoKind::Development)),
                None => return Err(UseCaseError::NotFound("development")),
            }
            // Every write of a floor plan holds its development, so nothing changes it now.
            sqlx::query_as(
                "SELECT photos_version, deleted_at IS NOT NULL FROM properties.floor_plans \
                 WHERE workspace_id = $1 AND id = $2 AND development_id = $3",
            )
            .bind(workspace_id)
            .bind(id)
            .bind(development_id)
            .fetch_optional(conn)
            .await?
        }
    };
    match found {
        None => Err(UseCaseError::NotFound("owner of the photos")),
        Some((_, true)) => Err(takes_no_photos(owner.kind())),
        Some((version, false)) => Ok(version),
    }
}

/// The version of its images, and whether it was removed.
pub async fn lock_development(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<(i64, bool)>, UseCaseError> {
    let found = sqlx::query_as(
        "SELECT photos_version, deleted_at IS NOT NULL FROM properties.developments \
         WHERE workspace_id = $1 AND id = $2 FOR NO KEY UPDATE",
    );
    let found = found.bind(workspace_id).bind(id);
    Ok(found.fetch_optional(conn).await?)
}

/// Without the removed ones, and the floor plan only in its own development.
async fn read_version(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
) -> Result<i64, UseCaseError> {
    let sql = match owner {
        PhotoOwner::Property(_) => {
            "SELECT photos_version FROM properties.properties \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND transferred_at IS NULL"
        }
        PhotoOwner::Development(_) => {
            "SELECT photos_version FROM properties.developments \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL"
        }
        PhotoOwner::FloorPlan { .. } => {
            "SELECT f.photos_version FROM properties.floor_plans f JOIN properties.developments d \
             ON d.workspace_id = f.workspace_id AND d.id = f.development_id \
             WHERE f.workspace_id = $1 AND f.id = $2 AND f.deleted_at IS NULL \
             AND d.deleted_at IS NULL AND d.id = $3"
        }
    };
    let version = sqlx::query_scalar(sql).bind(workspace_id).bind(owner.id());
    let version = match owner {
        PhotoOwner::FloorPlan { development_id, .. } => version.bind(development_id),
        _ => version,
    };
    let version = version.fetch_optional(conn).await?;
    version.ok_or(UseCaseError::NotFound("owner of the photos"))
}

async fn write_order(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let (table, column) = names(owner.kind());
    let shown = site_listing_copy::photo_order(conn, workspace_id, owner).await?;
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE properties.photos ph SET position = o.position::smallint \
         FROM unnest($3::uuid[]) WITH ORDINALITY AS o (id, position) \
         WHERE ph.workspace_id = $1 AND ph.{column} = $2 AND ph.id = o.id"
    )))
    .bind(workspace_id)
    .bind(owner.id())
    .bind(ids)
    .execute(&mut *conn)
    .await?;
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE {table} SET photos_version = photos_version + 1 \
         WHERE workspace_id = $1 AND id = $2"
    )))
    .bind(workspace_id)
    .bind(owner.id())
    .execute(&mut *conn)
    .await?;
    if site_listing_copy::photo_order(conn, workspace_id, owner).await? != shown {
        site_listing_copy::touch(conn, workspace_id, owner.id()).await?;
    }
    Ok(())
}

async fn places(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
) -> Result<Vec<PhotoPlace>, UseCaseError> {
    let (_, column) = names(owner.kind());
    let rows: Vec<(Uuid, Uuid, i16)> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT id, batch_id, batch_place FROM properties.photos \
         WHERE workspace_id = $1 AND {column} = $2 ORDER BY position"
    )))
    .bind(workspace_id)
    .bind(owner.id())
    .fetch_all(conn)
    .await?;
    let places = rows
        .into_iter()
        .map(|(id, batch_id, batch_place)| PhotoPlace {
            id,
            batch_id,
            batch_place,
        });
    Ok(places.collect())
}

/// In its place in the album.
pub(super) async fn insert_photo(
    conn: &mut PgConnection,
    photo: &Photo,
    versions_bytes: i64,
) -> Result<(), UseCaseError> {
    let record = photo.record();
    let places = places(&mut *conn, record.workspace_id, record.owner).await?;
    let (_, column) = names(record.owner.kind());
    let size = |pixels: u32| i32::try_from(pixels).unwrap_or(i32::MAX);
    let versions = record.versions.iter();
    let (widths, heights): (Vec<i32>, Vec<i32>) = versions
        .map(|version| (size(version.width), size(version.height)))
        .unzip();
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO properties.photos (id, workspace_id, {column}, file_id, action_id, \
         sent_by_member_id, batch_id, batch_place, position, status, caption, content_type, \
         sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, \
         next_attempt_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $17, $18, \
         0, now(), $16, $16)"
    )))
    .bind(record.id)
    .bind(record.workspace_id)
    .bind(record.owner.id())
    .bind(record.file_id)
    .bind(record.action_id)
    .bind(record.sent_by_member_id)
    .bind(record.batch_id)
    .bind(record.batch_place)
    .bind(i16::try_from(places.len() + 1).unwrap_or(i16::MAX))
    .bind(record.status.as_str())
    .bind(&record.caption)
    .bind(record.photo_type.as_str())
    .bind(&record.sha256[..])
    .bind(record.size_bytes)
    .bind(versions_bytes)
    .bind(record.created_at)
    .bind(widths)
    .bind(heights)
    .execute(&mut *conn)
    .await?;
    let new = PhotoPlace {
        id: record.id,
        batch_id: record.batch_id,
        batch_place: record.batch_place,
    };
    let ids = placed(&places, new);
    write_order(conn, record.workspace_id, record.owner, &ids).await
}

/// As `hold_space` decides: a full server is not what the person can act on.
async fn photos_waiting(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    owner: PhotoOwner,
    there: usize,
    space: &PhotoSpace,
) -> Result<Option<PhotosWaiting>, UseCaseError> {
    let PhotoOwner::Property(property_id) = owner else {
        return Ok(None);
    };
    let (count, smallest): (i64, Option<i64>) = sqlx::query_as(
        "SELECT count(*), min(f.size_bytes) FROM properties.arrivals a \
         JOIN properties.departure_package_files f ON f.package_id = a.package_id AND f.kind = 'photo' \
         WHERE a.workspace_id = $1 AND a.property_id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_one(&mut *conn)
    .await?;
    if count == 0 {
        return Ok(None);
    }
    let used: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(size_bytes + versions_bytes), 0)::bigint FROM properties.photos WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_one(conn)
    .await?;
    let reason = if there >= PhotoKind::Property.max_photos() {
        WaitingReason::TooMany
    } else if used + smallest.unwrap_or_default() + MAX_VERSIONS_BYTES > space.account_bytes {
        WaitingReason::NoSpace
    } else {
        WaitingReason::Arriving
    };
    Ok(Some(PhotosWaiting { count, reason }))
}

/// Until the cleanup, a photo made again has its old versions too. Below this the operator is told, and what people
/// send comes first.
const FREE_TO_REDO: u64 = 25;
const MAX_VERSIONS: u64 = MAX_VERSIONS_BYTES.unsigned_abs();

/// The copies of who left are on the same disk, and of no account.
const PACKAGED: &str = "SELECT coalesce(sum(k.size_bytes), 0)::bigint FROM properties.departure_package_files k \
     WHERE k.kind IN ('photo', 'photo_version') AND k.arrived_at IS NULL";

/// One upload at a time in the whole server, until the end of the transaction.
pub(super) async fn hold_space(
    conn: &mut PgConnection,
    photo: &Photo,
    space: &PhotoSpace,
) -> Result<(), UseCaseError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('properties.photos', 0))")
        .execute(&mut *conn)
        .await?;
    let (account, total): (i64, i64) = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT coalesce(sum(size_bytes + versions_bytes) FILTER (WHERE workspace_id = $1), 0)::bigint, \
         coalesce(sum(size_bytes + versions_bytes), 0)::bigint + ({PACKAGED}) FROM properties.photos"
    )))
    .bind(photo.record().workspace_id)
    .fetch_one(conn)
    .await?;
    let kind = photo.record().owner.kind();
    let needed = photo.record().size_bytes + MAX_VERSIONS_BYTES;
    if account + needed > space.account_bytes {
        return Err(no_space(
            "photo_space_full",
            match kind {
                PhotoKind::Property => {
                    "O espaço de fotos desta conta acabou, contando as dos imóveis removidos. \
                     Nenhuma foto foi apagada. Remova as que não usa para enviar outras."
                }
                _ => {
                    "O espaço de imagens desta conta acabou, contando as fotos dos imóveis e o que \
                     foi removido. Nenhuma imagem foi apagada. Remova as que não usa para enviar outras."
                }
            },
        ));
    }
    if total + needed > space.total_bytes
        || !space.disk.space()?.has_room_for(needed.unsigned_abs())
    {
        return Err(no_space(
            "photo_server_full",
            match kind {
                PhotoKind::Property => {
                    "O envio de fotos está parado por falta de espaço no Imobflix. \
                     Nenhuma foto foi apagada. Tente de novo mais tarde."
                }
                _ => {
                    "O envio de imagens está parado por falta de espaço no Imobflix. \
                     Nenhuma imagem foi apagada. Tente de novo mais tarde."
                }
            },
        ));
    }
    Ok(())
}

fn no_space(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::LimitReached {
        code,
        message: message.into(),
        retry_after: None,
    }
}

async fn hold_room(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    photo: &Photo,
    space: &PhotoSpace,
) -> Result<Registered, UseCaseError> {
    let record = photo.record();
    lock_owner(conn, writer, record.owner).await?;
    let kind = record.owner.kind();
    let (_, column) = names(kind);
    let repeated: Option<Uuid> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM properties.photos WHERE workspace_id = $1 AND {column} = $2 \
         AND sent_by_member_id = $3 AND action_id = $4"
    )))
    .bind(record.workspace_id)
    .bind(record.owner.id())
    .bind(record.sent_by_member_id)
    .bind(record.action_id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = repeated {
        return Ok(Registered::Repeated(id));
    }
    let (count, has_same): (i64, bool) = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT count(*), coalesce(bool_or(sha256 = $3), false) FROM properties.photos \
         WHERE workspace_id = $1 AND {column} = $2"
    )))
    .bind(record.workspace_id)
    .bind(record.owner.id())
    .bind(&record.sha256[..])
    .fetch_one(&mut *conn)
    .await?;
    if has_same {
        let message = match kind {
            PhotoKind::Property => "Esta foto já está neste imóvel.",
            PhotoKind::Development => "Esta imagem já está neste empreendimento.",
            PhotoKind::FloorPlan => "Esta imagem já está nesta planta.",
        };
        return Err(UseCaseError::Refused(message.into()));
    }
    let most = kind.max_photos();
    if count.unsigned_abs() >= most as u64 {
        let there = match kind {
            PhotoKind::Property => "fotos neste imóvel",
            PhotoKind::Development => "imagens neste empreendimento",
            PhotoKind::FloorPlan => "imagens nesta planta",
        };
        let message = format!("Já são {most} {there}. Remova alguma antes de enviar outra.");
        return Err(UseCaseError::validation("file", &message));
    }
    hold_space(conn, photo, space).await?;
    Ok(Registered::New)
}

#[async_trait]
impl PhotoRepository for PostgresPhotoRepository {
    async fn album(
        &self,
        workspace_id: Uuid,
        owner: PhotoOwner,
    ) -> Result<PhotoAlbum, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let version = read_version(&mut tx, workspace_id, owner).await?;
        let (_, column) = names(owner.kind());
        let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM properties.photos ph \
             WHERE ph.workspace_id = $1 AND ph.{column} = $2 ORDER BY ph.position"
        )))
        .bind(workspace_id)
        .bind(owner.id())
        .fetch_all(&mut *tx)
        .await?;
        let there = rows.len();
        let waiting = photos_waiting(&mut tx, workspace_id, owner, there, &self.space).await?;
        tx.commit().await?;
        let photos = rows.into_iter().map(TryInto::try_into);
        Ok(PhotoAlbum {
            version,
            waiting,
            photos: photos.collect::<Result<_, _>>()?,
        })
    }

    async fn check_room(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
    ) -> Result<Registered, UseCaseError> {
        let mut tx = self.door.open(writer.actor).await?;
        let room = hold_room(&mut tx, writer, photo, &self.space).await?;
        tx.rollback().await?;
        Ok(room)
    }

    async fn register(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<Registered, UseCaseError> {
        let record = photo.record();
        let mut tx = self.door.open(writer.actor).await?;
        if let Registered::Repeated(id) = hold_room(&mut tx, writer, photo, &self.space).await? {
            return Ok(Registered::Repeated(id));
        }
        insert_photo(&mut tx, photo, MAX_VERSIONS_BYTES).await?;
        tell_captor(&mut tx, writer, record.owner.id(), &[Told::Photos]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(Registered::New)
    }

    async fn covers(
        &self,
        seen: SeenBy,
        kind: PhotoKind,
        owner_ids: &[Uuid],
    ) -> Result<Vec<Photo>, UseCaseError> {
        let (table, column) = names(kind);
        let condition = match kind {
            PhotoKind::Property => seen_by("p", 3),
            // Only an individual account has them, and there everybody sees them.
            PhotoKind::Development | PhotoKind::FloorPlan => {
                "$3::text = 'account' AND $4::uuid IS NULL".into()
            }
        };
        let rows = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT DISTINCT ON (ph.{column}) {COLUMNS} FROM properties.photos ph \
             JOIN {table} p ON p.workspace_id = ph.workspace_id AND p.id = ph.{column} \
             WHERE ph.workspace_id = $1 AND ph.{column} = ANY ($2) AND ph.status = 'ready' \
             AND {condition} ORDER BY ph.{column}, ph.position"
        )))
        .bind(seen.workspace_id)
        .bind(owner_ids);
        let rows: Vec<PhotoRow> = bind_seen!(rows, seen).fetch_all(&self.pool).await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn reorder(
        &self,
        writer: &Writer<'_>,
        owner: PhotoOwner,
        order: PhotoOrder,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        let version = lock_owner(&mut tx, writer, owner).await?;
        if version != order.version {
            return Err(UseCaseError::Conflict("photos".into()));
        }
        let places = places(&mut tx, workspace_id, owner).await?;
        let mut current: Vec<Uuid> = places.iter().map(|photo| photo.id).collect();
        let mut sent = order.ids.clone();
        current.sort_unstable();
        sent.sort_unstable();
        if current != sent {
            let all = match owner.kind() {
                PhotoKind::Property => "fotos do imóvel",
                PhotoKind::Development => "imagens do empreendimento",
                PhotoKind::FloorPlan => "imagens da planta",
            };
            let message = format!("Envie todas as {all}, cada uma uma vez.");
            return Err(UseCaseError::validation("photo_ids", &message));
        }
        write_order(&mut tx, workspace_id, owner, &order.ids).await?;
        tell_captor(&mut tx, writer, owner.id(), &[Told::Photos]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn set_caption(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        caption: Option<String>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.door.open(writer.actor).await?;
        lock_owner(&mut tx, writer, record.owner).await?;
        let written = sqlx::query(
            "UPDATE properties.photos SET caption = $3, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(caption)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("photo"));
        }
        tell_captor(&mut tx, writer, record.owner.id(), &[Told::Photos]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn prepare_again(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.door.open(writer.actor).await?;
        lock_owner(&mut tx, writer, record.owner).await?;
        let written = sqlx::query(
            "UPDATE properties.photos SET status = 'preparing', attempts = 0, \
             next_attempt_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND status = 'failed'",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() > 0 {
            tell_captor(&mut tx, writer, record.owner.id(), &[Told::Photos]).await?;
            outbox::publish(&mut tx, &audit).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.door.open(writer.actor).await?;
        lock_owner(&mut tx, writer, record.owner).await?;
        let shown =
            site_listing_copy::photo_order(&mut tx, record.workspace_id, record.owner).await?;
        if shown.contains(&record.id) {
            site_listing_copy::touch(&mut tx, record.workspace_id, record.owner.id()).await?;
        }
        let removed =
            sqlx::query("DELETE FROM properties.photos WHERE workspace_id = $1 AND id = $2")
                .bind(record.workspace_id)
                .bind(record.id)
                .execute(&mut *tx)
                .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("photo"));
        }
        let places = places(&mut tx, record.workspace_id, record.owner).await?;
        let ids: Vec<Uuid> = places.iter().map(|photo| photo.id).collect();
        write_order(&mut tx, record.workspace_id, record.owner, &ids).await?;
        tell_captor(&mut tx, writer, record.owner.id(), &[Told::Photos]).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn take_next(&self) -> Result<Option<TakenPhoto>, UseCaseError> {
        let new: Option<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
            "UPDATE properties.photos ph SET attempts = ph.attempts + 1, \
             next_attempt_at = now() + interval '5 minutes' \
             WHERE ph.id = (SELECT due.id FROM properties.photos due \
                 LEFT JOIN properties.properties p \
                   ON p.workspace_id = due.workspace_id AND p.id = due.property_id \
                 LEFT JOIN properties.floor_plans f \
                   ON f.workspace_id = due.workspace_id AND f.id = due.floor_plan_id \
                 LEFT JOIN properties.developments d ON d.workspace_id = due.workspace_id \
                   AND d.id = coalesce(due.development_id, f.development_id) \
                 WHERE due.status = 'preparing' AND due.next_attempt_at <= now() \
                 AND p.deleted_at IS NULL AND p.anonymized_at IS NULL \
                 AND f.deleted_at IS NULL AND d.deleted_at IS NULL \
                 ORDER BY due.next_attempt_at, due.id LIMIT 1 FOR UPDATE OF due SKIP LOCKED) \
             RETURNING {COLUMNS}"
        )))
        .fetch_optional(&self.pool)
        .await?;
        let row = match new {
            Some(row) => row,
            None if self
                .space
                .disk
                .space()?
                .keeps_free(FREE_TO_REDO, MAX_VERSIONS) =>
            {
                match logo::take_behind(&self.pool).await? {
                    Some(row) => row,
                    None => return Ok(None),
                }
            }
            None => return Ok(None),
        };
        let attempts = row.attempts;
        let photo: Photo = row.try_into()?;
        // Read after the photo is taken: a change from now on finds the photo behind it.
        let logo = match photo.record().owner.kind() {
            PhotoKind::Property | PhotoKind::Development => {
                logo::find(&self.pool, photo.record().workspace_id).await?
            }
            PhotoKind::FloorPlan => PhotoLogo::default(),
        };
        Ok(Some(TakenPhoto {
            photo,
            attempts,
            logo,
        }))
    }

    async fn record_versions(
        &self,
        photo: &Photo,
        versions: &[PreparedVersion],
    ) -> Result<Recorded, UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        let locked = lock_owner_for_job(&mut tx, record.workspace_id, record.owner).await;
        let is_there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.photos WHERE workspace_id = $1 AND id = $2)",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .fetch_one(&mut *tx)
        .await?;
        if !is_there {
            return Ok(Recorded::PhotoGone);
        }
        match locked {
            Err(UseCaseError::Refused(_)) => return Ok(Recorded::Ignored),
            locked => locked?,
        };
        let sizes = |of: fn(&PreparedVersion) -> u32| -> Vec<i32> {
            versions
                .iter()
                .map(|version| of(version).cast_signed())
                .collect()
        };
        let bytes: usize = versions.iter().map(|version| version.webp.len()).sum();
        let written = sqlx::query(
            "UPDATE properties.photos SET status = 'ready', version_widths = $3, \
             version_heights = $4, versions_bytes = $5, logo_version = $6, logo_ended = $6, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 \
             AND (status = 'preparing' OR (status = 'ready' AND logo_ended <= $6))",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(sizes(|version| version.version.width))
        .bind(sizes(|version| version.version.height))
        .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
        .bind(record.logo_version)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(match written.rows_affected() {
            0 => Recorded::Ignored,
            _ => Recorded::Saved,
        })
    }

    async fn postpone(&self, photo: &Photo) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE properties.photos SET attempts = greatest(attempts - 1, 0), \
             next_attempt_at = now() + least(greatest(now() - updated_at, interval '1 minute'), interval '1 hour') \
             WHERE workspace_id = $1 AND id = $2 AND status <> 'failed'",
        )
        .bind(photo.record().workspace_id)
        .bind(photo.record().id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn record_failure(&self, photo: &Photo) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE properties.photos SET status = CASE status WHEN 'preparing' THEN 'failed' ELSE status END, \
             logo_ended = CASE status WHEN 'ready' THEN greatest(logo_ended, $3) ELSE logo_ended END, \
             updated_at = now() WHERE workspace_id = $1 AND id = $2 AND status <> 'failed'",
        )
        .bind(photo.record().workspace_id)
        .bind(photo.record().id)
        .bind(photo.record().logo_version)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn used_bytes(&self) -> Result<i64, UseCaseError> {
        let used = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT coalesce(sum(size_bytes + versions_bytes), 0)::bigint + ({PACKAGED}) FROM properties.photos"
        )));
        Ok(used.fetch_one(&self.pool).await?)
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        let ids = sqlx::query_scalar(
            "SELECT workspace_id FROM properties.code_counters \
             UNION SELECT workspace_id FROM properties.properties \
             UNION SELECT workspace_id FROM properties.developments \
             UNION SELECT workspace_id FROM properties.photo_logos",
        );
        Ok(ids.fetch_all(&self.pool).await?)
    }

    async fn logo_versions(
        &self,
        workspace_id: Uuid,
    ) -> Result<HashMap<Uuid, PhotoLogoVersions>, UseCaseError> {
        let rows: Vec<(Uuid, i32, i32, Option<OffsetDateTime>)> = sqlx::query_as(
            "SELECT file_id, logo_version, logo_ended, CASE status WHEN 'ready' THEN updated_at END \
             FROM properties.photos WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(file_id, shown, ended, since)| {
                let versions = PhotoLogoVersions {
                    shown,
                    ended,
                    since,
                };
                (file_id, versions)
            })
            .collect())
    }

    async fn logo(&self, workspace_id: Uuid) -> Result<PhotoLogo, UseCaseError> {
        logo::find(&self.pool, workspace_id).await
    }

    async fn logo_progress(
        &self,
        workspace_id: Uuid,
        logo_version: i32,
    ) -> Result<LogoProgress, UseCaseError> {
        logo::progress(&self.pool, workspace_id, logo_version).await
    }

    async fn change_logo(
        &self,
        actor: &Actor,
        change: &PhotoLogoChange,
        audit: OutboxEvent,
    ) -> Result<Option<String>, UseCaseError> {
        logo::change(&self.door, actor, change, audit).await
    }
}
