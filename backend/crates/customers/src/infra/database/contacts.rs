use shared_kernel::{Document, DocumentType, Encryption, UseCaseError};
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::stored;
use crate::enterprise::entities::{Address, Contact, ContactData};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, LegalBasis, MaritalStatus, Rg, WhatsApp,
};

const DOCUMENT_UNIQUE: &str = "contacts_document_unique";

#[derive(sqlx::FromRow)]
struct ContactRow {
    id: Uuid,
    workspace_id: Uuid,
    contact_type: String,
    name: String,
    whatsapp: String,
    email: Option<String>,
    document_type: Option<String>,
    document: Option<String>,
    rg: Option<Vec<u8>>,
    rg_issuer: Option<String>,
    birth_date: Option<Date>,
    marital_status: Option<String>,
    profession: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    profiles: Vec<String>,
    notes: Option<String>,
    first_contact_on: Date,
    source: Option<String>,
    legal_basis: String,
    external_reference: Option<String>,
    version: i64,
}

impl ContactRow {
    fn into_contact(self, encryption: &Encryption) -> Result<Contact, UseCaseError> {
        let document = self
            .document_type
            .zip(self.document)
            .map(|(document_type, number)| {
                stored(
                    "contacts.document_type",
                    DocumentType::parse(&document_type),
                )
                .map(|document_type| Document::restore(document_type, number))
            })
            .transpose()?;
        let rg = self
            .rg
            .map(|rg| encryption.decrypt(&rg_context(self.id), &rg))
            .transpose()?
            .map(Rg::restore);
        let data = ContactData {
            contact_type: stored(
                "contacts.contact_type",
                ContactType::parse(&self.contact_type),
            )?,
            name: self.name,
            whatsapp: WhatsApp::restore(self.whatsapp),
            email: self.email.map(Email::restore),
            document,
            rg,
            rg_issuer: self.rg_issuer,
            birth_date: self.birth_date,
            marital_status: self
                .marital_status
                .map(|value| stored("contacts.marital_status", MaritalStatus::parse(&value)))
                .transpose()?,
            profession: self.profession,
            address: Address {
                zip_code: self.zip_code,
                street: self.street,
                number: self.street_number,
                complement: self.complement,
                district: self.district,
                city: self.city,
                state: self.state,
            },
            profiles: self
                .profiles
                .iter()
                .map(|value| stored("contacts.profiles", ContactProfile::parse(value)))
                .collect::<Result<_, _>>()?,
            notes: self.notes,
            first_contact_on: self.first_contact_on,
            source: self
                .source
                .map(|value| stored("contacts.source", LeadSource::parse(&value)))
                .transpose()?,
            legal_basis: stored("contacts.legal_basis", LegalBasis::parse(&self.legal_basis))?,
            external_reference: self.external_reference,
        };
        Ok(Contact::restore(
            self.id,
            self.workspace_id,
            self.version,
            data,
        ))
    }
}

fn rg_context(contact_id: Uuid) -> String {
    format!("customers.rg:{contact_id}")
}

pub async fn insert(
    conn: &mut PgConnection,
    encryption: &Encryption,
    contact: &Contact,
) -> Result<(), UseCaseError> {
    let data = contact.data();
    let rg = data
        .rg
        .as_ref()
        .map(|rg| encryption.encrypt(&rg_context(contact.id()), rg.number()))
        .transpose()?;
    let profiles: Vec<&str> = data.profiles.iter().map(|value| value.as_str()).collect();
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, email, \
         document_type, document, rg, rg_issuer, birth_date, marital_status, profession, zip_code, street, \
         street_number, complement, district, city, state, profiles, notes, first_contact_on, source, \
         legal_basis, external_reference, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, \
         $21, $22, $23, $24, $25, $26, $27, now(), now())",
    )
    .bind(contact.id())
    .bind(contact.workspace_id())
    .bind(contact.version())
    .bind(data.contact_type.as_str())
    .bind(&data.name)
    .bind(data.whatsapp.as_e164())
    .bind(data.email.as_ref().map(Email::address))
    .bind(
        data.document
            .as_ref()
            .map(|document| document.document_type().as_str()),
    )
    .bind(data.document.as_ref().map(Document::number))
    .bind(rg)
    .bind(&data.rg_issuer)
    .bind(data.birth_date)
    .bind(data.marital_status.map(MaritalStatus::as_str))
    .bind(&data.profession)
    .bind(&data.address.zip_code)
    .bind(&data.address.street)
    .bind(&data.address.number)
    .bind(&data.address.complement)
    .bind(&data.address.district)
    .bind(&data.address.city)
    .bind(&data.address.state)
    .bind(profiles)
    .bind(&data.notes)
    .bind(data.first_contact_on)
    .bind(data.source.map(LeadSource::as_str))
    .bind(data.legal_basis.as_str())
    .bind(&data.external_reference)
    .execute(conn)
    .await
    .map_err(document_taken)?;
    Ok(())
}

pub fn document_taken(error: sqlx::Error) -> UseCaseError {
    match &error {
        sqlx::Error::Database(database) if database.constraint() == Some(DOCUMENT_UNIQUE) => {
            UseCaseError::validation("document", "Este documento já está em outro cadastro.")
        }
        _ => error.into(),
    }
}

pub async fn find(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<Contact>, UseCaseError> {
    sqlx::query_as::<_, ContactRow>(
        "SELECT id, workspace_id, version, contact_type, name, whatsapp, email, document_type, document, rg, \
         rg_issuer, birth_date, marital_status, profession, zip_code, street, street_number, complement, \
         district, city, state, profiles, notes, first_contact_on, source, legal_basis, external_reference \
         FROM customers.contacts WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .map(|row| row.into_contact(encryption))
    .transpose()
}

pub async fn hold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let held: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    if ids.iter().all(|id| held.contains(id)) {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("contact"))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::{encryption, full_contact_data, insert_contact};

    fn contact(workspace_id: Uuid, data: ContactData) -> Contact {
        Contact::new(workspace_id, data, clock::now()).unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_contact_round_trips_only_in_its_workspace_and_the_rg_is_encrypted(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let mut conn = pool.acquire().await.unwrap();
        let full = contact(ana, full_contact_data());
        insert(&mut conn, &encryption(), &full).await.unwrap();
        let bare = insert_contact(&pool, ana, "Caio Inventado").await;

        for stored in [&full, &bare] {
            let found = find(&mut conn, &encryption(), ana, stored.id())
                .await
                .unwrap()
                .unwrap();
            assert!(found == *stored);
            assert!(
                find(&mut conn, &encryption(), bia, stored.id())
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(hold(&mut conn, ana, &[stored.id()]).await.is_ok());
            assert!(matches!(
                hold(&mut conn, bia, &[stored.id()]).await,
                Err(UseCaseError::NotFound("contact"))
            ));
        }
        let row: String =
            sqlx::query_scalar("SELECT c::text FROM customers.contacts c WHERE id = $1")
                .bind(full.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let rg = full.data().rg.as_ref().unwrap().number();
        let rg_in_hex: String = rg.bytes().map(|byte| format!("{byte:02x}")).collect();
        assert!(!row.contains(rg) && !row.contains(&rg_in_hex));

        sqlx::query("UPDATE customers.contacts SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            find(&mut conn, &encryption(), ana, full.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(hold(&mut conn, ana, &[full.id()]).await.is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_document_belongs_to_one_contact_per_workspace_even_at_the_same_time(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let requests: Vec<_> = (0..8)
            .map(|_| {
                let pool = pool.clone();
                let contact = contact(ana, full_contact_data());
                tokio::spawn(async move {
                    let mut conn = pool.acquire().await.unwrap();
                    insert(&mut conn, &encryption(), &contact).await
                })
            })
            .collect();
        let mut stored = 0;
        for request in requests {
            match request.await.unwrap() {
                Ok(()) => stored += 1,
                Err(error) => {
                    assert_eq!(error.status().as_u16(), 422);
                    assert_eq!(error.body().error.field.as_deref(), Some("document"));
                }
            }
        }
        assert_eq!(stored, 1);

        let mut conn = pool.acquire().await.unwrap();
        let elsewhere = contact(bia, full_contact_data());
        insert(&mut conn, &encryption(), &elsewhere).await.unwrap();
    }
}
