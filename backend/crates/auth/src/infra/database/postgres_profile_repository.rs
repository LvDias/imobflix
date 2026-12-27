use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared_kernel::{UseCaseError, clock};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::postgres_person_event_repository::insert_person_event;
use crate::application::ports::Secrets;
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{
    BankDetails, Contact, Creci, Identification, PersonEvent, Presentation, Profile, ProfileData,
    Registration, ServiceArea, SocialLink, StepData, StoredFile,
};
use crate::enterprise::value_objects::{
    AccountType, CreciStatus, CreciType, Document, DocumentType, PixKey, PixKeyType, ProfileFile,
};

pub struct PostgresProfileRepository {
    pool: PgPool,
    secrets: Arc<dyn Secrets>,
}

impl PostgresProfileRepository {
    pub fn new(pool: PgPool, secrets: Arc<dyn Secrets>) -> Self {
        Self { pool, secrets }
    }

    fn encrypt(
        &self,
        user_id: Uuid,
        column: &str,
        value: Option<&str>,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        value
            .map(|value| self.secrets.encrypt(&context(user_id, column), value))
            .transpose()
    }

    fn decrypt(
        &self,
        user_id: Uuid,
        column: &str,
        value: Option<Vec<u8>>,
    ) -> Result<Option<String>, UseCaseError> {
        value
            .map(|value| self.secrets.decrypt(&context(user_id, column), &value))
            .transpose()
    }

    fn profile_data(&self, row: ProfileRow) -> Result<ProfileData, UseCaseError> {
        let user_id = row.user_id;
        let account_type = self.decrypt(user_id, "bank_account_type", row.bank_account_type)?;
        let pix_key = self.decrypt(user_id, "pix_key", row.pix_key)?;
        Ok(ProfileData {
            identification: Identification {
                full_name: row.full_name,
                professional_name: row.professional_name,
                document: document(row.document_type, row.document),
            },
            creci: Creci {
                number: row.creci_number,
                state: row.creci_state,
                creci_type: CreciType::parse_optional("type", row.creci_type)?,
                status: CreciStatus::parse_optional("status", row.creci_status)?,
                agency: row.agency,
                position: row.position,
            },
            contact: Contact {
                zip_code: row.zip_code,
                street: row.street,
                number: row.street_number,
                complement: row.complement,
                district: row.district,
                city: row.city,
                state: row.state,
                phones: row.phones,
                website: row.website,
                social_links: row
                    .social_links
                    .0
                    .into_iter()
                    .map(|link| SocialLink {
                        network: link.network,
                        address: link.address,
                    })
                    .collect(),
            },
            service_area: ServiceArea {
                cities: row.cities,
                neighborhoods: row.neighborhoods,
                specialties: row.specialties,
            },
            presentation: Presentation {
                presentation: row.presentation,
                languages: row.languages,
                experience: row.experience,
            },
            bank_details: BankDetails {
                bank_name: self.decrypt(user_id, "bank_name", row.bank_name)?,
                branch: self.decrypt(user_id, "bank_branch", row.bank_branch)?,
                account: self.decrypt(user_id, "bank_account", row.bank_account)?,
                account_type: AccountType::parse_optional("bank_account_type", account_type)?,
                pix_key: PixKeyType::parse_optional("pix_key", row.pix_key_type)?
                    .zip(pix_key)
                    .map(|(key_type, value)| PixKey::restore(key_type, value)),
            },
            photo: stored_file(row.photo_workspace_id, row.photo_key),
            creci_card: stored_file(row.creci_card_workspace_id, row.creci_card_key),
            versions: [
                row.identification_version,
                row.creci_version,
                row.contact_version,
                row.service_area_version,
                row.presentation_version,
                row.bank_details_version,
            ],
        })
    }
}

fn context(user_id: Uuid, column: &str) -> String {
    format!("broker_profiles.{column}:{user_id}")
}

pub(super) fn document(document_type: Option<String>, number: Option<String>) -> Option<Document> {
    let document_type = DocumentType::parse(&document_type?)?;
    Some(Document::restore(document_type, number?))
}

pub(super) fn stored_file(workspace_id: Option<Uuid>, key: Option<String>) -> Option<StoredFile> {
    Some(StoredFile {
        workspace_id: workspace_id?,
        key: key?,
    })
}

async fn ensure_row(conn: &mut PgConnection, user_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.broker_profiles (user_id, created_at, updated_at) VALUES ($1, $2, $2) \
         ON CONFLICT (user_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(clock::now())
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct SocialLinkRow {
    network: String,
    address: String,
}

#[derive(sqlx::FromRow)]
struct RegistrationRow {
    name: String,
    holder_document_type: Option<String>,
    holder_document: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    user_id: Uuid,
    full_name: Option<String>,
    professional_name: Option<String>,
    document_type: Option<String>,
    document: Option<String>,
    photo_workspace_id: Option<Uuid>,
    photo_key: Option<String>,
    identification_version: i32,
    creci_number: Option<String>,
    creci_state: Option<String>,
    creci_type: Option<String>,
    creci_status: Option<String>,
    creci_card_workspace_id: Option<Uuid>,
    creci_card_key: Option<String>,
    agency: Option<String>,
    position: Option<String>,
    creci_version: i32,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    phones: Vec<String>,
    website: Option<String>,
    social_links: Json<Vec<SocialLinkRow>>,
    contact_version: i32,
    cities: Vec<String>,
    neighborhoods: Vec<String>,
    specialties: Vec<String>,
    service_area_version: i32,
    presentation: Option<String>,
    languages: Vec<String>,
    experience: Option<String>,
    presentation_version: i32,
    bank_name: Option<Vec<u8>>,
    bank_branch: Option<Vec<u8>>,
    bank_account: Option<Vec<u8>>,
    bank_account_type: Option<Vec<u8>>,
    pix_key_type: Option<String>,
    pix_key: Option<Vec<u8>>,
    bank_details_version: i32,
}

#[async_trait]
impl ProfileRepository for PostgresProfileRepository {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<Profile>, UseCaseError> {
        let registration = sqlx::query_as::<_, RegistrationRow>(
            "SELECT u.name, w.holder_document_type, w.holder_document FROM auth.users u \
             LEFT JOIN auth.members m ON m.user_id = u.id AND m.role = 'owner' AND m.kind = 'individual' AND m.deleted_at IS NULL \
             LEFT JOIN auth.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL \
             WHERE u.id = $1 AND u.deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(registration) = registration else {
            return Ok(None);
        };
        let data = sqlx::query_as::<_, ProfileRow>(
            "SELECT * FROM auth.broker_profiles WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?
        .map(|row| self.profile_data(row))
        .transpose()?
        .unwrap_or_default();
        Ok(Some(Profile::restore(
            Registration {
                name: registration.name,
                holder_document: document(
                    registration.holder_document_type,
                    registration.holder_document,
                ),
            },
            data,
        )))
    }

    async fn save_step(
        &self,
        user_id: Uuid,
        data: &StepData,
        expected_version: i32,
        event: Option<&PersonEvent>,
    ) -> Result<(), UseCaseError> {
        let query = match data {
            StepData::Identification(data) => sqlx::query(
                "UPDATE auth.broker_profiles SET full_name = $4, professional_name = $5, \
                 document_type = $6, document = $7, \
                 identification_version = identification_version + 1, updated_at = $3 \
                 WHERE user_id = $1 AND identification_version = $2",
            )
            .bind(user_id)
            .bind(expected_version)
            .bind(clock::now())
            .bind(&data.full_name)
            .bind(&data.professional_name)
            .bind(data.document.as_ref().map(|d| d.document_type().as_str()))
            .bind(data.document.as_ref().map(Document::number)),
            StepData::Creci(data) => sqlx::query(
                "UPDATE auth.broker_profiles SET creci_number = $4, creci_state = $5, \
                 creci_type = $6, creci_status = $7, agency = $8, position = $9, \
                 creci_version = creci_version + 1, updated_at = $3 \
                 WHERE user_id = $1 AND creci_version = $2",
            )
            .bind(user_id)
            .bind(expected_version)
            .bind(clock::now())
            .bind(&data.number)
            .bind(&data.state)
            .bind(data.creci_type.map(CreciType::as_str))
            .bind(data.status.map(CreciStatus::as_str))
            .bind(&data.agency)
            .bind(&data.position),
            StepData::Contact(data) => sqlx::query(
                "UPDATE auth.broker_profiles SET zip_code = $4, street = $5, street_number = $6, \
                 complement = $7, district = $8, city = $9, state = $10, phones = $11, \
                 website = $12, social_links = $13, \
                 contact_version = contact_version + 1, updated_at = $3 \
                 WHERE user_id = $1 AND contact_version = $2",
            )
            .bind(user_id)
            .bind(expected_version)
            .bind(clock::now())
            .bind(&data.zip_code)
            .bind(&data.street)
            .bind(&data.number)
            .bind(&data.complement)
            .bind(&data.district)
            .bind(&data.city)
            .bind(&data.state)
            .bind(&data.phones)
            .bind(&data.website)
            .bind(Json(
                data.social_links
                    .iter()
                    .map(|link| SocialLinkRow {
                        network: link.network.clone(),
                        address: link.address.clone(),
                    })
                    .collect::<Vec<_>>(),
            )),
            StepData::ServiceArea(data) => sqlx::query(
                "UPDATE auth.broker_profiles SET cities = $4, neighborhoods = $5, specialties = $6, \
                 service_area_version = service_area_version + 1, updated_at = $3 \
                 WHERE user_id = $1 AND service_area_version = $2",
            )
            .bind(user_id)
            .bind(expected_version)
            .bind(clock::now())
            .bind(&data.cities)
            .bind(&data.neighborhoods)
            .bind(&data.specialties),
            StepData::Presentation(data) => sqlx::query(
                "UPDATE auth.broker_profiles SET presentation = $4, languages = $5, experience = $6, \
                 presentation_version = presentation_version + 1, updated_at = $3 \
                 WHERE user_id = $1 AND presentation_version = $2",
            )
            .bind(user_id)
            .bind(expected_version)
            .bind(clock::now())
            .bind(&data.presentation)
            .bind(&data.languages)
            .bind(&data.experience),
            StepData::BankDetails(data) => {
                let encrypt = |column, value| self.encrypt(user_id, column, value);
                sqlx::query(
                    "UPDATE auth.broker_profiles SET bank_name = $4, bank_branch = $5, \
                     bank_account = $6, bank_account_type = $7, pix_key_type = $8, pix_key = $9, \
                     bank_details_version = bank_details_version + 1, updated_at = $3 \
                     WHERE user_id = $1 AND bank_details_version = $2",
                )
                .bind(user_id)
                .bind(expected_version)
                .bind(clock::now())
                .bind(encrypt("bank_name", data.bank_name.as_deref())?)
                .bind(encrypt("bank_branch", data.branch.as_deref())?)
                .bind(encrypt("bank_account", data.account.as_deref())?)
                .bind(encrypt(
                    "bank_account_type",
                    data.account_type.map(AccountType::as_str),
                )?)
                .bind(data.pix_key.as_ref().map(|key| key.key_type().as_str()))
                .bind(encrypt("pix_key", data.pix_key.as_ref().map(PixKey::value))?)
            }
        };

        let mut tx = self.pool.begin().await?;
        ensure_row(&mut tx, user_id).await?;
        if query.execute(&mut *tx).await?.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("profile".into()));
        }
        if let Some(event) = event {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn replace_file(
        &self,
        user_id: Uuid,
        file: ProfileFile,
        stored: Option<StoredFile>,
        event: &PersonEvent,
    ) -> Result<Option<StoredFile>, UseCaseError> {
        let (select, update) = match file {
            ProfileFile::Photo => (
                "SELECT photo_workspace_id, photo_key FROM auth.broker_profiles \
                 WHERE user_id = $1 FOR UPDATE",
                "UPDATE auth.broker_profiles SET photo_workspace_id = $2, photo_key = $3, \
                 updated_at = $4 WHERE user_id = $1",
            ),
            ProfileFile::CreciCard => (
                "SELECT creci_card_workspace_id, creci_card_key FROM auth.broker_profiles \
                 WHERE user_id = $1 FOR UPDATE",
                "UPDATE auth.broker_profiles SET creci_card_workspace_id = $2, creci_card_key = $3, \
                 updated_at = $4 WHERE user_id = $1",
            ),
        };
        let mut tx = self.pool.begin().await?;
        ensure_row(&mut tx, user_id).await?;
        let (workspace_id, key): (Option<Uuid>, Option<String>) = sqlx::query_as(select)
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query(update)
            .bind(user_id)
            .bind(stored.as_ref().map(|stored| stored.workspace_id))
            .bind(stored.as_ref().map(|stored| &stored.key))
            .bind(clock::now())
            .execute(&mut *tx)
            .await?;
        insert_person_event(&mut tx, event).await?;
        tx.commit().await?;
        Ok(stored_file(workspace_id, key))
    }

    async fn record_reveal(&self, event: &PersonEvent) -> Result<(), UseCaseError> {
        insert_person_event(&mut *self.pool.acquire().await?, event).await
    }
}
