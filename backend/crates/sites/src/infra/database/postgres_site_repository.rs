use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, outbox};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::SiteRepository;
use crate::enterprise::entities::{OffReason, Portrait, PortraitSize, PreviousLook, Site};
use crate::enterprise::value_objects::{Accent, Look, SiteAddress, WhatsApp};

const SELECT: &str = "SELECT s.*, (SELECT c.address FROM sites.addresses c \
     WHERE c.site_id = s.id AND c.is_current) AS address FROM sites.sites s";
/// It goes up only when an old look could be read wrong.
const LOOK_FORMAT: u32 = 1;
const RETIRED_ADDRESS: &str = "sites.retired_addresses";

#[derive(Serialize, Deserialize)]
struct StoredSize {
    width: u32,
    height: u32,
}

fn store_look(look: &Look) -> Result<Value, UseCaseError> {
    let mut stored = serde_json::to_value(look)
        .map_err(|error| UseCaseError::Internal(format!("a look of a site: {error}")))?;
    stored["format"] = LOOK_FORMAT.into();
    Ok(stored)
}

fn store_previous(previous: &PreviousLook) -> Result<Value, UseCaseError> {
    let mut stored = store_look(&previous.look)?;
    stored["accent"] = previous.accent.as_str().into();
    Ok(stored)
}

/// `None` for one of a later version of the product.
fn read_look(mut stored: Value) -> Option<Look> {
    let format = stored.as_object_mut()?.remove("format")?;
    let look: Look = serde_json::from_value(stored.clone()).ok()?;
    // `deny_unknown_fields` does not see the ones of a block or a picture without fields of its own.
    let is_whole = serde_json::to_value(&look).is_ok_and(|known| known == stored);
    (format == LOOK_FORMAT && is_whole && look.is_sound()).then_some(look)
}

fn read_previous(mut stored: Value) -> Option<PreviousLook> {
    let accent = stored.as_object_mut()?.remove("accent")?;
    Some(PreviousLook {
        accent: Accent::parse(accent.as_str()?)?,
        look: read_look(stored)?,
    })
}

#[derive(sqlx::FromRow)]
struct SiteRow {
    id: Uuid,
    workspace_id: Uuid,
    user_id: Uuid,
    is_on: bool,
    headline: Option<String>,
    accent: String,
    look: Option<Json<Value>>,
    previous_look: Option<Json<Value>>,
    whatsapp: Option<String>,
    portrait_key: Option<Uuid>,
    portrait_source: Option<String>,
    portrait_sizes: Json<Vec<StoredSize>>,
    address: Option<String>,
    address_changes: Vec<OffsetDateTime>,
    turned_on_at: Option<OffsetDateTime>,
    off_reason: Option<String>,
    version: i64,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<SiteRow> for Site {
    type Error = UseCaseError;

    fn try_from(row: SiteRow) -> Result<Self, Self::Error> {
        let accent = Accent::parse(&row.accent)
            .ok_or_else(|| UseCaseError::Internal("unknown sites.accent".into()))?;
        let sizes = row.portrait_sizes.0.into_iter().map(|size| PortraitSize {
            width: size.width,
            height: size.height,
        });
        let portrait = row.portrait_key.zip(row.portrait_source);
        // A page never fails because of it, and only another choice of the broker writes over it.
        let look = row.look.map(|stored| {
            read_look(stored.0).unwrap_or_else(|| {
                tracing::warn!(site_id = %row.id, "the look of a site cannot be read, and it shows the first ready one");
                Look::default()
            })
        });
        Ok(Self {
            id: row.id,
            workspace_id: row.workspace_id,
            user_id: row.user_id,
            version: row.version,
            is_on: row.is_on,
            address: row.address.map(SiteAddress::restore),
            address_changes: row.address_changes,
            headline: row.headline,
            accent,
            look: look.unwrap_or_default(),
            previous_look: row.previous_look.and_then(|stored| read_previous(stored.0)),
            whatsapp: row.whatsapp.map(WhatsApp::restore),
            portrait: portrait.map(|(key, source)| Portrait {
                key,
                source,
                sizes: sizes.collect(),
            }),
            turned_on_at: row.turned_on_at,
            off_reason: row.off_reason.as_deref().and_then(OffReason::parse),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

pub struct PostgresSiteRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresSiteRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }

    fn hash(&self, address: &SiteAddress) -> Vec<u8> {
        self.encryption
            .search_hash(RETIRED_ADDRESS, address.as_str())
    }
}

/// Everything of an account that is erased. Of its addresses only a hash stays, so that an old link never opens the
/// site of somebody else. The files are of `erase_portraits`.
pub async fn erase_site(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query("SELECT 1 FROM sites.sites WHERE workspace_id = $1 FOR UPDATE")
        .bind(workspace_id)
        .execute(&mut *conn)
        .await?;
    let addresses: Vec<String> =
        sqlx::query_scalar("DELETE FROM sites.addresses WHERE workspace_id = $1 RETURNING address")
            .bind(workspace_id)
            .fetch_all(&mut *conn)
            .await?;
    retire(conn, encryption, &addresses).await?;
    sqlx::query("DELETE FROM sites.templates WHERE workspace_id = $1")
        .bind(workspace_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM sites.sites WHERE workspace_id = $1")
        .bind(workspace_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// So that nobody chooses them: of sites that a restore of the backup lost. The ones that a site has now stay with it.
/// The answer is how many are reserved now.
pub async fn retire_addresses(
    conn: &mut PgConnection,
    encryption: &Encryption,
    addresses: &[String],
) -> Result<u64, UseCaseError> {
    for address in addresses {
        SiteAddress::parse(address)?;
    }
    let in_use: Vec<String> =
        sqlx::query_scalar("SELECT address FROM sites.addresses WHERE address = ANY($1)")
            .bind(addresses)
            .fetch_all(&mut *conn)
            .await?;
    let lost: Vec<String> = addresses
        .iter()
        .filter(|address| !in_use.contains(address))
        .cloned()
        .collect();
    retire(conn, encryption, &lost).await
}

async fn retire(
    conn: &mut PgConnection,
    encryption: &Encryption,
    addresses: &[String],
) -> Result<u64, UseCaseError> {
    let hashes: Vec<Vec<u8>> = addresses
        .iter()
        .map(|address| encryption.search_hash(RETIRED_ADDRESS, address))
        .collect();
    let retired = sqlx::query(
        "INSERT INTO sites.retired_addresses (address_hash, retired_at) \
         SELECT hash, now() FROM unnest($1::bytea[]) AS hash ON CONFLICT DO NOTHING",
    )
    .bind(hashes)
    .execute(conn)
    .await?;
    Ok(retired.rows_affected())
}

async fn store(conn: &mut PgConnection, site: &Site) -> Result<(), UseCaseError> {
    let sql = match site.version {
        1 => {
            "INSERT INTO sites.sites (id, workspace_id, version, user_id, is_on, headline, accent, whatsapp, \
             portrait_key, portrait_source, portrait_sizes, address_changes, turned_on_at, updated_at, created_at, off_reason) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14, $15) \
             ON CONFLICT (workspace_id) DO NOTHING"
        }
        _ => {
            "UPDATE sites.sites SET version = $3, user_id = $4, is_on = $5, headline = $6, accent = $7, \
             whatsapp = $8, portrait_key = $9, portrait_source = $10, portrait_sizes = $11, \
             address_changes = $12, turned_on_at = $13, updated_at = $14, off_reason = $15 \
             WHERE id = $1 AND workspace_id = $2 AND version = $3 - 1"
        }
    };
    let portrait = site.portrait.as_ref();
    let sizes = portrait.map_or(&[][..], |portrait| &portrait.sizes);
    let sizes = sizes.iter().map(|size| StoredSize {
        width: size.width,
        height: size.height,
    });
    let stored = sqlx::query(sql)
        .bind(site.id)
        .bind(site.workspace_id)
        .bind(site.version)
        .bind(site.user_id)
        .bind(site.is_on)
        .bind(&site.headline)
        .bind(site.accent.as_str())
        .bind(site.whatsapp.as_ref().map(WhatsApp::as_e164))
        .bind(portrait.map(|portrait| portrait.key))
        .bind(portrait.map(|portrait| &portrait.source))
        .bind(Json(sizes.collect::<Vec<_>>()))
        .bind(&site.address_changes)
        .bind(site.turned_on_at)
        .bind(site.updated_at)
        .bind(site.off_reason.map(OffReason::as_str))
        .execute(conn)
        .await?;
    if stored.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("site".into()));
    }
    Ok(())
}

#[async_trait]
impl SiteRepository for PostgresSiteRepository {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Site>, UseCaseError> {
        let sql = format!("{SELECT} WHERE s.workspace_id = $1");
        let row: Option<SiteRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(TryInto::try_into).transpose()
    }

    async fn find_by_address(&self, address: &SiteAddress) -> Result<Option<Site>, UseCaseError> {
        let sql =
            format!("{SELECT} JOIN sites.addresses a ON a.site_id = s.id WHERE a.address = $1");
        let row: Option<SiteRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(address.as_str())
            .fetch_optional(&self.pool)
            .await?;
        row.map(TryInto::try_into).transpose()
    }

    async fn find_by_portrait(&self, portrait_key: Uuid) -> Result<Option<Site>, UseCaseError> {
        let sql = format!("{SELECT} WHERE s.portrait_key = $1");
        let row: Option<SiteRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(portrait_key)
            .fetch_optional(&self.pool)
            .await?;
        row.map(TryInto::try_into).transpose()
    }

    async fn available(
        &self,
        workspace_id: Uuid,
        addresses: &[SiteAddress],
    ) -> Result<Vec<SiteAddress>, UseCaseError> {
        let texts: Vec<&str> = addresses.iter().map(SiteAddress::as_str).collect();
        let hashes: Vec<Vec<u8>> = addresses.iter().map(|address| self.hash(address)).collect();
        let free: Vec<String> = sqlx::query_scalar(
            "SELECT asked.address FROM unnest($2::text[], $3::bytea[]) AS asked (address, hash) \
             WHERE NOT EXISTS (SELECT 1 FROM sites.addresses a \
             WHERE a.address = asked.address AND a.workspace_id <> $1) \
             AND NOT EXISTS (SELECT 1 FROM sites.retired_addresses r WHERE r.address_hash = asked.hash)",
        )
        .bind(workspace_id)
        .bind(texts)
        .bind(hashes)
        .fetch_all(&self.pool)
        .await?;
        let is_free = |address: &&SiteAddress| free.iter().any(|one| one == address.as_str());
        Ok(addresses.iter().filter(is_free).cloned().collect())
    }

    async fn save(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        store(&mut tx, site).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save_look(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let previous = site.previous_look.as_ref().map(store_previous);
        let mut tx = self.pool.begin().await?;
        store(&mut tx, site).await?;
        sqlx::query(
            "UPDATE sites.sites SET look = $3, previous_look = $4 WHERE id = $1 AND workspace_id = $2",
        )
        .bind(site.id)
        .bind(site.workspace_id)
        .bind(Json(store_look(&site.look)?))
        .bind(previous.transpose()?.map(Json))
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save_address(&self, site: &Site, event: &OutboxEvent) -> Result<bool, UseCaseError> {
        let Some(address) = &site.address else {
            return Err(UseCaseError::Internal("a site without its address".into()));
        };
        let mut tx = self.pool.begin().await?;
        store(&mut tx, site).await?;
        sqlx::query(
            "UPDATE sites.addresses SET is_current = false \
             WHERE site_id = $1 AND workspace_id = $2 AND is_current",
        )
        .bind(site.id)
        .bind(site.workspace_id)
        .execute(&mut *tx)
        .await?;
        let taken = sqlx::query(
            "INSERT INTO sites.addresses (address, site_id, workspace_id, is_current, created_at) \
             VALUES ($1, $2, $3, true, $4) ON CONFLICT (address) DO UPDATE SET is_current = true \
             WHERE addresses.site_id = excluded.site_id",
        )
        .bind(address.as_str())
        .bind(site.id)
        .bind(site.workspace_id)
        .bind(site.updated_at)
        .execute(&mut *tx)
        .await?;
        // After the insertion: it waits for an account that is being erased with this same address.
        let is_retired: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sites.retired_addresses WHERE address_hash = $1)",
        )
        .bind(self.hash(address))
        .fetch_one(&mut *tx)
        .await?;
        if taken.rows_affected() == 0 || is_retired {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, event).await
    }
}

#[cfg(test)]
mod tests;
