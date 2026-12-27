use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::postgres_profile_repository::{document, stored_file};
use crate::enterprise::entities::{
    Contact, Creci, Identification, Presentation, Profile, ProfileData, PublicBroker, Registration,
    ServiceArea, StoredFile,
};
use crate::enterprise::value_objects::{CreciStatus, CreciType, ProfileFile};

pub struct PostgresPublicBrokerRepository {
    pool: PgPool,
}

#[derive(sqlx::FromRow)]
struct BrokerRow {
    user_id: Uuid,
    name: String,
    holder_document_type: String,
    holder_document: String,
    identification_version: i32,
    professional_name: Option<String>,
    document_type: Option<String>,
    document: Option<String>,
    photo_workspace_id: Option<Uuid>,
    photo_key: Option<String>,
    creci_number: Option<String>,
    creci_state: Option<String>,
    creci_type: Option<String>,
    creci_status: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    cities: Vec<String>,
    neighborhoods: Vec<String>,
    specialties: Vec<String>,
    presentation: Option<String>,
    languages: Vec<String>,
}

impl PostgresPublicBrokerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn find(&self, workspace_id: Uuid) -> Result<Option<PublicBroker>, UseCaseError> {
        Ok(self
            .profile(workspace_id)
            .await?
            .map(|(user_id, profile)| PublicBroker::new(user_id, &profile)))
    }

    pub async fn photo(&self, workspace_id: Uuid) -> Result<Option<StoredFile>, UseCaseError> {
        Ok(self
            .profile(workspace_id)
            .await?
            .and_then(|(_, profile)| profile.file(ProfileFile::Photo).cloned()))
    }

    /// Without the columns that no site needs, so the bank details are neither read nor opened.
    async fn profile(&self, workspace_id: Uuid) -> Result<Option<(Uuid, Profile)>, UseCaseError> {
        let row = sqlx::query_as::<_, BrokerRow>(
            "SELECT u.id AS user_id, u.name, w.holder_document_type, w.holder_document, \
             coalesce(p.identification_version, 0) AS identification_version, \
             p.professional_name, p.document_type, p.document, p.photo_workspace_id, p.photo_key, \
             p.creci_number, p.creci_state, p.creci_type, p.creci_status, \
             p.zip_code, p.street, p.street_number, p.district, p.city, p.state, \
             coalesce(p.cities, '{}') AS cities, coalesce(p.neighborhoods, '{}') AS neighborhoods, \
             coalesce(p.specialties, '{}') AS specialties, p.presentation, \
             coalesce(p.languages, '{}') AS languages \
             FROM auth.workspaces w \
             JOIN auth.members m ON m.workspace_id = w.id AND m.role = 'owner' AND m.deleted_at IS NULL \
             JOIN auth.users u ON u.id = m.user_id AND u.deleted_at IS NULL \
             LEFT JOIN auth.broker_profiles p ON p.user_id = u.id \
             WHERE w.id = $1 AND w.kind = 'individual' AND w.suspended_at IS NULL AND w.deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let registration = Registration {
                name: row.name,
                holder_document: document(
                    Some(row.holder_document_type),
                    Some(row.holder_document),
                ),
            };
            let data = ProfileData {
                identification: Identification {
                    full_name: None,
                    professional_name: row.professional_name,
                    document: document(row.document_type, row.document),
                },
                creci: Creci {
                    number: row.creci_number,
                    state: row.creci_state,
                    creci_type: CreciType::parse_optional("type", row.creci_type)?,
                    status: CreciStatus::parse_optional("status", row.creci_status)?,
                    ..Creci::default()
                },
                contact: Contact {
                    zip_code: row.zip_code,
                    street: row.street,
                    number: row.street_number,
                    district: row.district,
                    city: row.city,
                    state: row.state,
                    ..Contact::default()
                },
                service_area: ServiceArea {
                    cities: row.cities,
                    neighborhoods: row.neighborhoods,
                    specialties: row.specialties,
                },
                presentation: Presentation {
                    presentation: row.presentation,
                    languages: row.languages,
                    ..Presentation::default()
                },
                photo: stored_file(row.photo_workspace_id, row.photo_key),
                versions: [row.identification_version, 0, 0, 0, 0, 0],
                ..ProfileData::default()
            };
            Ok((row.user_id, Profile::restore(registration, data)))
        })
        .transpose()
    }
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    use super::*;
    use crate::context::AuthContext;
    use crate::enterprise::entities::{MissingBrokerItem, PublicCreci};
    use crate::enterprise::value_objects::{PublishingItem, Role};
    use crate::test_support::{
        context, insert_agency, insert_member, insert_user, insert_workspace,
    };

    const CPF_A: &str = "52998224725";
    const CPF_B: &str = "11144477735";
    const CPF_C: &str = "39053344705";
    const CNPJ: &str = "11222333000181";

    async fn insert_broker(pool: &PgPool, cpf: &str, phone: &str) -> (Uuid, Uuid) {
        let user = insert_user(pool, &format!("{phone}@example.com"), phone).await;
        let workspace = insert_workspace(pool, cpf).await;
        insert_member(pool, workspace, user, Role::Owner).await;
        (user, workspace)
    }

    async fn insert_profile(pool: &PgPool, user: Uuid, photo_workspace: Uuid, name: &str) {
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
             photo_workspace_id, photo_key, creci_card_workspace_id, creci_card_key, \
             identification_version, creci_number, creci_state, creci_type, creci_status, zip_code, street, street_number, district, city, state, phones, cities, \
             neighborhoods, specialties, presentation, languages, bank_name, created_at, updated_at) \
             VALUES ($1, 'Nome Completo', $3, 'cpf', '39053344705', $2, 'photos/' || $1, $2, 'cards/' || $1, 1, '12345', 'GO', \
             'individual', 'active', '74000000', 'Rua Inventada', '10', 'Centro', 'Goiânia', 'GO', \
             '{+5562900000009}', '{Goiânia}', '{Setor Bueno}', '{Casas}', 'Olá', '{Português}', \
             'not sealed', now(), now())",
        )
        .bind(user)
        .bind(photo_workspace)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn change(pool: &PgPool, sql: &'static str, id: Uuid) {
        let changed = sqlx::query(sql).bind(id).execute(pool).await.unwrap();
        assert_eq!(changed.rows_affected(), 1, "{sql}");
    }

    async fn missing(context: &AuthContext, workspace: Uuid) -> Vec<MissingBrokerItem> {
        let broker = context.public_broker(workspace).await.unwrap();
        broker.unwrap().missing
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn each_account_shows_only_the_profile_of_its_owner(pool: PgPool) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001").await;
        let (bia, b) = insert_broker(&pool, CPF_B, "62900000002").await;
        let assistant = insert_user(&pool, "caio@example.com", "62900000003").await;
        insert_member(&pool, a, assistant, Role::Assistant).await;
        insert_profile(&pool, ana, a, "Ana Imóveis").await;
        insert_profile(&pool, assistant, a, "Outra Pessoa").await;
        // The photo of this one was sent while another account was open.
        insert_profile(&pool, bia, a, "Bia Imóveis").await;
        let context = context(pool.clone());

        for (user, workspace, name) in [(ana, a, "Ana Imóveis"), (bia, b, "Bia Imóveis")] {
            let expected = PublicBroker {
                user_id: user,
                professional_name: Some(name.into()),
                creci: Some(PublicCreci {
                    number: "12345".into(),
                    state: "GO".into(),
                    is_company: false,
                }),
                presentation: Some("Olá".into()),
                cities: vec!["Goiânia".into()],
                neighborhoods: vec!["Setor Bueno".into()],
                specialties: vec!["Casas".into()],
                languages: vec!["Português".into()],
                photo_key: Some(format!("photos/{user}")),
                missing: vec![],
            };
            let found = context.public_broker(workspace).await.unwrap();
            assert_eq!(found, Some(expected));

            assert_eq!(context.broker_photo(workspace).await.unwrap(), None);
            let bytes = name.as_bytes().to_vec();
            let key = format!("photos/{user}");
            context
                .storage
                .put(a, &key, bytes.clone(), "image/jpeg")
                .await
                .unwrap();
            assert_eq!(context.broker_photo(workspace).await.unwrap(), Some(bytes));
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_the_closed_list_of_the_profile_leaves(pool: PgPool) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001").await;
        insert_profile(&pool, ana, a, "Ana Imóveis").await;
        let broker = context(pool).public_broker(a).await.unwrap().unwrap();

        let shown = format!("{broker:?}");
        for hidden in [
            "@example.com",
            "62900000001",
            "62900000009",
            CPF_A,
            "39053344705",
            "Nome Completo",
            "Pessoa Inventada",
            "cards/",
            "74000000",
            "Rua Inventada",
            "not sealed",
        ] {
            assert!(!shown.contains(hidden), "{hidden}");
        }
        // Without `..`: a new field does not compile until somebody looks at this list.
        let PublicBroker {
            user_id: _,
            professional_name: _,
            creci,
            presentation: _,
            cities: _,
            neighborhoods: _,
            specialties: _,
            languages: _,
            photo_key: _,
            missing: _,
        } = broker;
        let PublicCreci {
            number: _,
            state: _,
            is_company: _,
        } = creci.unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn what_is_missing_is_told_one_by_one(pool: PgPool) {
        use MissingBrokerItem::{ProfessionalName, Publishing};

        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001").await;
        let context = context(pool.clone());
        // Until the first step is saved, the document is the one of the account.
        assert_eq!(
            missing(&context, a).await,
            [
                ProfessionalName,
                Publishing(PublishingItem::Creci),
                Publishing(PublishingItem::Photo),
                Publishing(PublishingItem::Address),
                Publishing(PublishingItem::ServiceArea),
            ]
        );
        assert_eq!(context.broker_photo(a).await.unwrap(), None);

        for (sql, item) in [
            (
                "UPDATE auth.broker_profiles SET professional_name = NULL WHERE user_id = $1",
                ProfessionalName,
            ),
            (
                "UPDATE auth.broker_profiles SET document_type = NULL, document = NULL WHERE user_id = $1",
                Publishing(PublishingItem::Document),
            ),
            (
                "UPDATE auth.broker_profiles SET creci_status = 'suspended' WHERE user_id = $1",
                Publishing(PublishingItem::Creci),
            ),
            (
                "UPDATE auth.broker_profiles SET photo_workspace_id = NULL, photo_key = NULL WHERE user_id = $1",
                Publishing(PublishingItem::Photo),
            ),
            (
                "UPDATE auth.broker_profiles SET street_number = NULL WHERE user_id = $1",
                Publishing(PublishingItem::Address),
            ),
            (
                "UPDATE auth.broker_profiles SET cities = '{}' WHERE user_id = $1",
                Publishing(PublishingItem::ServiceArea),
            ),
        ] {
            insert_profile(&pool, ana, a, "Ana Imóveis").await;
            assert_eq!(missing(&context, a).await, []);
            change(&pool, sql, ana).await;
            assert_eq!(missing(&context, a).await, [item]);
            change(
                &pool,
                "DELETE FROM auth.broker_profiles WHERE user_id = $1",
                ana,
            )
            .await;
        }

        insert_profile(&pool, ana, a, "Ana Imóveis").await;
        change(
            &pool,
            "UPDATE auth.broker_profiles SET creci_type = 'company' WHERE user_id = $1",
            ana,
        )
        .await;
        let creci = context.public_broker(a).await.unwrap().unwrap().creci;
        assert!(creci.unwrap().is_company);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn nobody_is_found_in_an_agency_or_in_a_suspended_or_closed_account(pool: PgPool) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001").await;
        insert_profile(&pool, ana, a, "Ana Imóveis").await;
        let agency = insert_agency(&pool, CNPJ).await;
        insert_member(&pool, agency, ana, Role::Owner).await;
        let context = context(pool.clone());
        let key = format!("photos/{ana}");
        context
            .storage
            .put(a, &key, vec![1], "image/jpeg")
            .await
            .unwrap();

        for id in [agency, Uuid::now_v7()] {
            assert_eq!(context.public_broker(id).await.unwrap(), None);
            assert_eq!(context.broker_photo(id).await.unwrap(), None);
        }
        for (close, open, id) in [
            (
                "UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1",
                "UPDATE auth.workspaces SET suspended_at = NULL WHERE id = $1",
                a,
            ),
            (
                "UPDATE auth.workspaces SET deleted_at = now() WHERE id = $1",
                "UPDATE auth.workspaces SET deleted_at = NULL WHERE id = $1",
                a,
            ),
            (
                "UPDATE auth.users SET deleted_at = now() WHERE id = $1",
                "UPDATE auth.users SET deleted_at = NULL WHERE id = $1",
                ana,
            ),
        ] {
            assert!(context.public_broker(a).await.unwrap().is_some());
            assert_eq!(context.broker_photo(a).await.unwrap(), Some(vec![1]));
            change(&pool, close, id).await;
            assert_eq!(context.public_broker(a).await.unwrap(), None, "{close}");
            assert_eq!(context.broker_photo(a).await.unwrap(), None, "{close}");
            change(&pool, open, id).await;
        }
    }

    /// How long the answer takes must not say why there is no site.
    #[sqlx::test(migrations = "./migrations")]
    async fn every_account_costs_the_same_queries(
        options: PgPoolOptions,
        database: PgConnectOptions,
    ) {
        // The database counts the statements of each connection, so there is only one.
        let pool = options
            .max_connections(1)
            .connect_with(database)
            .await
            .unwrap();
        let (ana, open) = insert_broker(&pool, CPF_A, "62900000001").await;
        insert_profile(&pool, ana, open, "Ana Imóveis").await;
        let (bia, without_creci) = insert_broker(&pool, CPF_B, "62900000002").await;
        insert_profile(&pool, bia, without_creci, "Bia Imóveis").await;
        change(
            &pool,
            "UPDATE auth.broker_profiles SET creci_status = 'suspended' WHERE user_id = $1",
            bia,
        )
        .await;
        let (_, suspended) = insert_broker(&pool, CPF_C, "62900000003").await;
        change(
            &pool,
            "UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1",
            suspended,
        )
        .await;
        let agency = insert_agency(&pool, CNPJ).await;
        let context = context(pool.clone());

        for id in [open, without_creci, suspended, agency, Uuid::nil()] {
            let before = executed(&pool).await;
            context.public_broker(id).await.unwrap();
            assert_eq!(executed(&pool).await - before, 1);
        }
    }

    async fn executed(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT coalesce(sum(generic_plans + custom_plans), 0)::bigint FROM pg_prepared_statements \
             WHERE statement NOT LIKE '%pg_prepared_statements%'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_the_owner_is_shown_and_only_while_in_the_account(pool: PgPool) {
        let a = insert_workspace(&pool, CPF_A).await;
        let first = insert_user(&pool, "caio@example.com", "62900000003").await;
        insert_member(&pool, a, first, Role::Assistant).await;
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        insert_member(&pool, a, ana, Role::Owner).await;
        insert_profile(&pool, first, a, "Outra Pessoa").await;
        insert_profile(&pool, ana, a, "Ana Imóveis").await;
        let context = context(pool.clone());
        let name = context
            .public_broker(a)
            .await
            .unwrap()
            .unwrap()
            .professional_name;
        assert_eq!(name.as_deref(), Some("Ana Imóveis"));
        change(
            &pool,
            "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1",
            ana,
        )
        .await;
        assert_eq!(context.public_broker(a).await.unwrap(), None);
    }
}
