use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::photo_row::{COLUMNS, PhotoRow};
use crate::application::ports::{PhotoSpace, PreparedVersion};
use crate::application::repositories::traits::{
    PhotoAlbum, PhotoOrder, PhotoRepository, Recorded, Registered,
};
use crate::enterprise::entities::{Photo, PhotoPlace, placed};
use crate::enterprise::value_objects::MAX_PHOTOS;

pub struct PostgresPhotoRepository {
    pool: PgPool,
    space: PhotoSpace,
}

impl PostgresPhotoRepository {
    pub fn new(pool: PgPool, space: PhotoSpace) -> Self {
        Self { pool, space }
    }
}

/// Held for the versions until they are ready. Those of a photo full of detail take about 2 MB.
const VERSIONS_BYTES: i64 = 3_000_000;

fn takes_no_photos() -> UseCaseError {
    UseCaseError::Refused(
        "Este imóvel foi removido ou ficou sem os dados do proprietário e não recebe mais fotos."
            .into(),
    )
}

/// Every write of a photo waits here, and so does the removal of its property.
async fn lock_property(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<i64, UseCaseError> {
    let found: Option<(i64, bool)> = sqlx::query_as(
        "SELECT photos_version, deleted_at IS NOT NULL OR anonymized_at IS NOT NULL FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_optional(conn)
    .await?;
    match found {
        None => Err(UseCaseError::NotFound("property")),
        Some((_, true)) => Err(takes_no_photos()),
        Some((version, false)) => Ok(version),
    }
}

async fn write_order(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.photos ph SET position = o.position::smallint \
         FROM unnest($3::uuid[]) WITH ORDINALITY AS o (id, position) \
         WHERE ph.workspace_id = $1 AND ph.property_id = $2 AND ph.id = o.id",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(ids)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE properties.properties SET photos_version = photos_version + 1 \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .execute(conn)
    .await?;
    Ok(())
}

async fn places(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Vec<PhotoPlace>, UseCaseError> {
    let rows: Vec<(Uuid, Uuid, i16)> = sqlx::query_as(
        "SELECT id, batch_id, batch_place FROM properties.photos \
         WHERE workspace_id = $1 AND property_id = $2 ORDER BY position",
    )
    .bind(workspace_id)
    .bind(property_id)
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

/// One upload at a time in the whole server, until the end of the transaction.
async fn hold_space(
    conn: &mut PgConnection,
    photo: &Photo,
    space: &PhotoSpace,
) -> Result<(), UseCaseError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('properties.photos', 0))")
        .execute(&mut *conn)
        .await?;
    let (account, total): (i64, i64) = sqlx::query_as(
        "SELECT coalesce(sum(size_bytes + versions_bytes) FILTER (WHERE workspace_id = $1), 0)::bigint, \
         coalesce(sum(size_bytes + versions_bytes), 0)::bigint FROM properties.photos",
    )
    .bind(photo.record().workspace_id)
    .fetch_one(conn)
    .await?;
    let needed = photo.record().size_bytes + VERSIONS_BYTES;
    if account + needed > space.account_bytes {
        return Err(no_space(
            "photo_space_full",
            "O espaço de fotos desta conta acabou, contando as dos imóveis removidos. \
             Nenhuma foto foi apagada. Remova as que não usa para enviar outras.",
        ));
    }
    if total + needed > space.total_bytes
        || !space.disk.space()?.has_room_for(needed.unsigned_abs())
    {
        return Err(no_space(
            "photo_server_full",
            "O envio de fotos está parado por falta de espaço no Imobflix. \
             Nenhuma foto foi apagada. Tente de novo mais tarde.",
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
    photo: &Photo,
    space: &PhotoSpace,
) -> Result<Registered, UseCaseError> {
    let record = photo.record();
    lock_property(conn, record.workspace_id, record.property_id).await?;
    let repeated: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM properties.photos WHERE workspace_id = $1 AND property_id = $2 \
         AND sent_by_member_id = $3 AND action_id = $4",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .bind(record.sent_by_member_id)
    .bind(record.action_id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = repeated {
        return Ok(Registered::Repeated(id));
    }
    let (count, has_same): (i64, bool) = sqlx::query_as(
        "SELECT count(*), coalesce(bool_or(sha256 = $3), false) FROM properties.photos \
         WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .bind(&record.sha256[..])
    .fetch_one(&mut *conn)
    .await?;
    if has_same {
        return Err(UseCaseError::Refused(
            "Esta foto já está neste imóvel.".into(),
        ));
    }
    if count.unsigned_abs() >= MAX_PHOTOS as u64 {
        return Err(UseCaseError::validation(
            "file",
            "Já são 40 fotos neste imóvel. Remova alguma antes de enviar outra.",
        ));
    }
    hold_space(conn, photo, space).await?;
    Ok(Registered::New)
}

#[async_trait]
impl PhotoRepository for PostgresPhotoRepository {
    async fn album(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<PhotoAlbum, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let version: i64 = sqlx::query_scalar(
            "SELECT photos_version FROM properties.properties \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("property"))?;
        let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM properties.photos ph \
             WHERE ph.workspace_id = $1 AND ph.property_id = $2 ORDER BY ph.position"
        )))
        .bind(workspace_id)
        .bind(property_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let photos = rows.into_iter().map(TryInto::try_into);
        Ok(PhotoAlbum {
            version,
            photos: photos.collect::<Result<_, _>>()?,
        })
    }

    async fn check_room(&self, photo: &Photo) -> Result<Registered, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let room = hold_room(&mut tx, photo, &self.space).await?;
        tx.rollback().await?;
        Ok(room)
    }

    async fn register(
        &self,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<Registered, UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        if let Registered::Repeated(id) = hold_room(&mut tx, photo, &self.space).await? {
            return Ok(Registered::Repeated(id));
        }
        let places = places(&mut tx, record.workspace_id, record.property_id).await?;
        sqlx::query(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, \
             sent_by_member_id, batch_id, batch_place, position, status, caption, content_type, \
             sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, \
             next_attempt_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, '{}', '{}', 0, \
             now(), $16, $16)",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.property_id)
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
        .bind(VERSIONS_BYTES)
        .bind(record.created_at)
        .execute(&mut *tx)
        .await?;
        let new = PhotoPlace {
            id: record.id,
            batch_id: record.batch_id,
            batch_place: record.batch_place,
        };
        let ids = placed(&places, new);
        write_order(&mut tx, record.workspace_id, record.property_id, &ids).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(Registered::New)
    }

    async fn covers(
        &self,
        workspace_id: Uuid,
        property_ids: &[Uuid],
    ) -> Result<Vec<Photo>, UseCaseError> {
        let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT DISTINCT ON (ph.property_id) {COLUMNS} FROM properties.photos ph \
             WHERE ph.workspace_id = $1 AND ph.property_id = ANY ($2) AND ph.status = 'ready' \
             ORDER BY ph.property_id, ph.position"
        )))
        .bind(workspace_id)
        .bind(property_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn reorder(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        order: PhotoOrder,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let version = lock_property(&mut tx, workspace_id, property_id).await?;
        if version != order.version {
            return Err(UseCaseError::Conflict("property photos".into()));
        }
        let places = places(&mut tx, workspace_id, property_id).await?;
        let mut current: Vec<Uuid> = places.iter().map(|photo| photo.id).collect();
        let mut sent = order.ids.clone();
        current.sort_unstable();
        sent.sort_unstable();
        if current != sent {
            return Err(UseCaseError::validation(
                "photo_ids",
                "Envie todas as fotos do imóvel, cada uma uma vez.",
            ));
        }
        write_order(&mut tx, workspace_id, property_id, &order.ids).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn set_caption(
        &self,
        photo: &Photo,
        caption: Option<String>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, record.workspace_id, record.property_id).await?;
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
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn prepare_again(&self, photo: &Photo, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, record.workspace_id, record.property_id).await?;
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
            outbox::publish(&mut tx, &audit).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, photo: &Photo, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, record.workspace_id, record.property_id).await?;
        let removed =
            sqlx::query("DELETE FROM properties.photos WHERE workspace_id = $1 AND id = $2")
                .bind(record.workspace_id)
                .bind(record.id)
                .execute(&mut *tx)
                .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("photo"));
        }
        let places = places(&mut tx, record.workspace_id, record.property_id).await?;
        let ids: Vec<Uuid> = places.iter().map(|photo| photo.id).collect();
        write_order(&mut tx, record.workspace_id, record.property_id, &ids).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn take_next(&self) -> Result<Option<(Photo, i16)>, UseCaseError> {
        let row: Option<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
            "UPDATE properties.photos ph SET attempts = ph.attempts + 1, \
             next_attempt_at = now() + interval '5 minutes' \
             WHERE ph.id = (SELECT due.id FROM properties.photos due \
                 JOIN properties.properties p \
                   ON p.workspace_id = due.workspace_id AND p.id = due.property_id \
                 WHERE due.status = 'preparing' AND due.next_attempt_at <= now() \
                 AND p.deleted_at IS NULL AND p.anonymized_at IS NULL \
                 ORDER BY due.next_attempt_at, due.id LIMIT 1 FOR UPDATE OF due SKIP LOCKED) \
             RETURNING {COLUMNS}"
        )))
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let attempts = row.attempts;
            Ok((row.try_into()?, attempts))
        })
        .transpose()
    }

    async fn record_versions(
        &self,
        photo: &Photo,
        versions: &[PreparedVersion],
    ) -> Result<Recorded, UseCaseError> {
        let record = photo.record();
        let mut tx = self.pool.begin().await?;
        let locked = lock_property(&mut tx, record.workspace_id, record.property_id).await;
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
             version_heights = $4, versions_bytes = $5, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND status = 'preparing'",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(sizes(|version| version.version.width))
        .bind(sizes(|version| version.version.height))
        .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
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
             WHERE workspace_id = $1 AND id = $2 AND status = 'preparing'",
        )
        .bind(photo.record().workspace_id)
        .bind(photo.record().id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn record_failure(&self, photo: &Photo) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE properties.photos SET status = 'failed', updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND status = 'preparing'",
        )
        .bind(photo.record().workspace_id)
        .bind(photo.record().id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn used_bytes(&self) -> Result<i64, UseCaseError> {
        let used = sqlx::query_scalar(
            "SELECT coalesce(sum(size_bytes + versions_bytes), 0)::bigint FROM properties.photos",
        );
        Ok(used.fetch_one(&self.pool).await?)
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        let ids = sqlx::query_scalar("SELECT DISTINCT workspace_id FROM properties.properties");
        Ok(ids.fetch_all(&self.pool).await?)
    }

    async fn file_ids(&self, workspace_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError> {
        let ids: Vec<Uuid> =
            sqlx::query_scalar("SELECT file_id FROM properties.photos WHERE workspace_id = $1")
                .bind(workspace_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(ids.into_iter().collect())
    }
}
