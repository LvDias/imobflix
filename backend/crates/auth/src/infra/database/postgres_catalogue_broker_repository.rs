use std::collections::{BTreeMap, BTreeSet};

use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_profile_repository::{document, stored_file};
use crate::enterprise::entities::creci_check::CreciCheckAnswer;
use crate::enterprise::entities::{
    Contact, Creci, Identification, Profile, ProfileData, PublicBroker, Registration, ServiceArea,
};
use crate::enterprise::value_objects::{CreciStatus, CreciType};

pub struct PostgresCatalogueBrokerRepository {
    pool: PgPool,
}

#[derive(sqlx::FromRow)]
struct BrokerRow {
    workspace_id: Uuid,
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
    is_barred: bool,
    approved_at: Option<OffsetDateTime>,
    is_same: bool,
}

impl PostgresCatalogueBrokerRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The owners of the individual accounts among these that are neither suspended nor closed, in one statement.
    /// The check of the CRECI comes in it, as in `PostgresPublicBrokerRepository`: one question for each person would be
    /// some hundreds of them at each request. Who is barred still comes, so that the person reads what is missing.
    pub async fn find(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, PublicBroker)>, UseCaseError> {
        let rows: Vec<BrokerRow> = sqlx::query_as(
            "SELECT w.id AS workspace_id, u.id AS user_id, u.name, w.holder_document_type, w.holder_document, \
             coalesce(p.identification_version, 0) AS identification_version, \
             p.professional_name, p.document_type, p.document, p.photo_workspace_id, p.photo_key, \
             p.creci_number, p.creci_state, p.creci_type, p.creci_status, \
             p.zip_code, p.street, p.street_number, p.district, p.city, p.state, \
             coalesce(p.cities, '{}') AS cities, c.barred_at IS NOT NULL AS is_barred, \
             CASE WHEN c.decision = 'approved' AND c.asked_at IS NULL THEN c.decided_at END AS approved_at, \
             coalesce(p.identification_version > 0 AND \
             (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type) \
             = (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type), \
             false) AS is_same \
             FROM auth.workspaces w \
             JOIN auth.members m ON m.workspace_id = w.id AND m.role = 'owner' AND m.deleted_at IS NULL \
             JOIN auth.users u ON u.id = m.user_id AND u.deleted_at IS NULL \
             LEFT JOIN auth.broker_profiles p ON p.user_id = u.id \
             LEFT JOIN auth.creci_checks c ON c.user_id = u.id \
             WHERE w.id = ANY($1) AND w.kind = 'individual' AND w.suspended_at IS NULL AND w.deleted_at IS NULL",
        )
        .bind(workspace_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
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
                        ..ServiceArea::default()
                    },
                    photo: stored_file(row.photo_workspace_id, row.photo_key),
                    versions: [row.identification_version, 0, 0, 0, 0, 0],
                    ..ProfileData::default()
                };
                let profile = Profile::restore(registration, data);
                let check = CreciCheckAnswer::of(row.is_barred, row.approved_at, row.is_same);
                Ok((
                    row.workspace_id,
                    PublicBroker::new(row.user_id, &profile, check),
                ))
            })
            .collect()
    }

    /// Of every account that exists, also suspended or closed.
    pub async fn access_epochs(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, i64>, UseCaseError> {
        let epochs: Vec<(Uuid, i64)> =
            sqlx::query_as("SELECT id, access_epoch FROM auth.workspaces WHERE id = ANY($1)")
                .bind(workspace_ids)
                .fetch_all(&self.pool)
                .await?;
        Ok(epochs.into_iter().collect())
    }

    pub async fn member_of(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let id = sqlx::query_scalar(
            "SELECT id FROM auth.members WHERE workspace_id = $1 AND user_id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(id)
    }

    pub async fn member_names(
        &self,
        workspace_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        let members: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT m.id, m.user_id, u.name FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             WHERE m.workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        // Who left and came back is one person with two members.
        let people: BTreeSet<Uuid> = members.iter().map(|(_, person, _)| *person).collect();
        if people.len() < 2 {
            return Ok(BTreeMap::new());
        }
        Ok(members
            .into_iter()
            .map(|(id, _, name)| (id, name))
            .collect())
    }
}

/// Ends at once every address released to or by the account of this person (criterion 29), and nothing brings it back.
///
/// Pending: nobody calls it. `PostgresPlatformCaseRepository::decide` has to, in its transaction and after the check is
/// saved, when our team suspends, and when it refuses for a reason that writes `barred_at`. Never when the person changes
/// the data by their own hand.
#[allow(dead_code, reason = "the decision of our team has yet to call it")]
pub async fn raise_access_epoch(
    conn: &mut PgConnection,
    owner_user_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE auth.workspaces SET access_epoch = access_epoch + 1 WHERE kind = 'individual' AND id IN \
         (SELECT workspace_id FROM auth.members WHERE user_id = $1 AND role = 'owner' AND deleted_at IS NULL)",
    )
    .bind(owner_user_id)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::application::usecases::catalogue_broker::{
        CatalogueBroker, ListedBroker, MissingCatalogueItem,
    };
    use crate::context::AuthContext;
    use crate::enterprise::entities::{MissingBrokerItem, PublicCreci};
    use crate::enterprise::value_objects::{PublishingItem, Role};
    use crate::test_support::{
        context, insert_agency, insert_member, insert_user, insert_workspace,
    };

    const CPF_A: &str = "52998224725";
    const CPF_B: &str = "11144477735";
    const CNPJ: &str = "11222333000181";

    async fn insert_profile(pool: &PgPool, user: Uuid, photo_workspace: Uuid, creci: &str) {
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
             photo_workspace_id, photo_key, identification_version, creci_number, creci_state, creci_type, \
             creci_status, zip_code, street, street_number, district, city, state, phones, cities, neighborhoods, \
             presentation, bank_name, created_at, updated_at) \
             VALUES ($1, 'Nome Completo', 'Ana Imóveis', 'cpf', '39053344705', $2, 'photos/' || $1, 1, $3, 'GO', \
             'individual', 'active', '74000000', 'Rua Inventada', '10', 'Centro', 'Aparecida', 'GO', \
             '{+5562900000009}', '{Goiânia}', '{Setor Bueno}', 'Olá', 'not sealed', now(), now())",
        )
        .bind(user)
        .bind(photo_workspace)
        .bind(creci)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_broker(pool: &PgPool, cpf: &str, phone: &str, creci: &str) -> (Uuid, Uuid) {
        let user = insert_user(pool, &format!("{phone}@example.com"), phone).await;
        let workspace = insert_workspace(pool, cpf).await;
        insert_member(pool, workspace, user, Role::Owner).await;
        insert_profile(pool, user, workspace, creci).await;
        (user, workspace)
    }

    fn listed(workspace_id: Uuid, number: &str) -> ListedBroker {
        ListedBroker {
            workspace_id,
            creci_state: "GO".into(),
            creci_number: number.into(),
        }
    }

    async fn run(pool: &PgPool, sql: &'static str) {
        let changed = sqlx::query(sql).execute(pool).await.unwrap();
        assert_ne!(changed.rows_affected(), 0, "{sql}");
    }

    async fn ids(context: &AuthContext, listed: &[ListedBroker]) -> Vec<Uuid> {
        let brokers = context.catalogue_brokers(listed).await.unwrap();
        brokers.iter().map(|broker| broker.workspace_id).collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_the_name_the_creci_and_the_cities_of_the_listed_ones_leave(pool: PgPool) {
        let (_, a) = insert_broker(&pool, CPF_A, "62900000001", "12.345-f").await;
        let (_, b) = insert_broker(&pool, CPF_B, "62900000002", "222").await;
        let context = context(pool);
        let expected = CatalogueBroker {
            workspace_id: a,
            professional_name: "Ana Imóveis".into(),
            creci: PublicCreci {
                number: "12.345-f".into(),
                state: "GO".into(),
                is_company: false,
            },
            cities: vec!["Goiânia".into()],
        };
        let of_a = listed(a, "0012345F");
        let found = context
            .catalogue_brokers(std::slice::from_ref(&of_a))
            .await
            .unwrap();
        assert_eq!(found, [expected]);

        let both = [of_a, listed(b, "222")];
        assert_eq!(ids(&context, &both).await, [a, b]);
        assert_eq!(ids(&context, &[]).await, [] as [Uuid; 0]);
    }

    /// Each one alone takes the account out at the next question, and undone brings it back.
    #[sqlx::test(migrations = "./migrations")]
    async fn who_does_not_take_part_is_out_at_the_next_question(pool: PgPool) {
        use MissingBrokerItem::{ProfessionalName, Publishing};
        use MissingCatalogueItem::{CreciCheck, ListedCreci, Profile};

        let (_, a) = insert_broker(&pool, CPF_A, "62900000001", "12345").await;
        let context = context(pool.clone());
        let list = [listed(a, "12345")];
        for (close, open, missing) in [
            (
                "UPDATE auth.workspaces SET suspended_at = now()",
                "UPDATE auth.workspaces SET suspended_at = NULL",
                None,
            ),
            (
                "UPDATE auth.workspaces SET deleted_at = now()",
                "UPDATE auth.workspaces SET deleted_at = NULL",
                None,
            ),
            (
                "UPDATE auth.members SET deleted_at = now()",
                "UPDATE auth.members SET deleted_at = NULL",
                None,
            ),
            (
                "UPDATE auth.users SET deleted_at = now()",
                "UPDATE auth.users SET deleted_at = NULL",
                None,
            ),
            (
                "UPDATE auth.broker_profiles SET professional_name = NULL",
                "UPDATE auth.broker_profiles SET professional_name = 'Ana Imóveis'",
                Some(Profile(ProfessionalName)),
            ),
            (
                "UPDATE auth.broker_profiles SET document_type = NULL, document = NULL",
                "UPDATE auth.broker_profiles SET document_type = 'cpf', document = '39053344705'",
                Some(Profile(Publishing(PublishingItem::Document))),
            ),
            (
                "UPDATE auth.broker_profiles SET creci_status = 'suspended'",
                "UPDATE auth.broker_profiles SET creci_status = 'active'",
                Some(Profile(Publishing(PublishingItem::Creci))),
            ),
            (
                "UPDATE auth.broker_profiles SET creci_type = 'intern'",
                "UPDATE auth.broker_profiles SET creci_type = 'individual'",
                Some(Profile(Publishing(PublishingItem::Creci))),
            ),
            (
                "UPDATE auth.broker_profiles SET photo_workspace_id = NULL, photo_key = NULL",
                "UPDATE auth.broker_profiles SET photo_workspace_id = (SELECT id FROM auth.workspaces), photo_key = 'k'",
                Some(Profile(Publishing(PublishingItem::Photo))),
            ),
            (
                "UPDATE auth.broker_profiles SET street_number = NULL",
                "UPDATE auth.broker_profiles SET street_number = '10'",
                Some(Profile(Publishing(PublishingItem::Address))),
            ),
            (
                "UPDATE auth.broker_profiles SET cities = '{}'",
                "UPDATE auth.broker_profiles SET cities = '{Goiânia}'",
                Some(Profile(Publishing(PublishingItem::ServiceArea))),
            ),
            (
                "UPDATE auth.broker_profiles SET creci_number = '99999'",
                "UPDATE auth.broker_profiles SET creci_number = '12345'",
                Some(ListedCreci),
            ),
            (
                "UPDATE auth.broker_profiles SET creci_state = 'SP'",
                "UPDATE auth.broker_profiles SET creci_state = 'GO'",
                Some(ListedCreci),
            ),
            // Our team suspended them.
            (
                "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, \
                 creci_number, creci_state, creci_type, decision, reason, decided_at, decided_by_user_id, barred_at, \
                 version, created_at, updated_at) \
                 SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, \
                 creci_type, 'suspended', 'reported', now(), gen_random_uuid(), now(), 1, now(), now() \
                 FROM auth.broker_profiles",
                "DELETE FROM auth.creci_checks",
                Some(CreciCheck),
            ),
            // Approved with another name.
            (
                "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, \
                 creci_number, creci_state, creci_type, decision, source, check_again_on, decided_at, \
                 decided_by_user_id, version, created_at, updated_at) \
                 SELECT user_id, 'Outro Nome', professional_name, document_type, document, creci_number, creci_state, \
                 creci_type, 'approved', 'council_search', current_date + 90, now(), gen_random_uuid(), 1, now(), now() \
                 FROM auth.broker_profiles",
                "UPDATE auth.creci_checks SET full_name = 'Nome Completo'",
                Some(CreciCheck),
            ),
        ] {
            assert_eq!(ids(&context, &list).await, [a], "before {close}");
            let whole = context.missing_for_the_catalogue(&list[0]).await.unwrap();
            assert_eq!(whole, Some(vec![]));
            run(&pool, close).await;
            assert_eq!(ids(&context, &list).await, [] as [Uuid; 0], "{close}");
            let told = context.missing_for_the_catalogue(&list[0]).await.unwrap();
            assert_eq!(told, missing.map(|item| vec![item]), "{close}");
            // The site and the catalogue ask the same of the account and of the profile. The check comes apart in a site.
            let public = context.public_broker(a).await.unwrap();
            let on_a_site = public.is_some_and(|broker| broker.missing.is_empty());
            let is_whole = matches!(missing, Some(ListedCreci | CreciCheck));
            assert_eq!(on_a_site, is_whole, "{close}");
            run(&pool, open).await;
        }
        assert_eq!(ids(&context, &list).await, [a]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn neither_an_agency_nor_who_only_works_in_the_account_takes_part(pool: PgPool) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001", "12345").await;
        let agency = insert_agency(&pool, CNPJ).await;
        insert_member(&pool, agency, ana, Role::Owner).await;
        let caio = insert_user(&pool, "caio@example.com", "62900000003").await;
        insert_member(&pool, a, caio, Role::Assistant).await;
        insert_profile(&pool, caio, a, "777").await;
        let context = context(pool);
        let list = [
            listed(agency, "12345"),
            listed(a, "777"),
            listed(Uuid::now_v7(), "12345"),
        ];
        assert_eq!(ids(&context, &list).await, [] as [Uuid; 0]);
        let told = context.missing_for_the_catalogue(&list[0]).await.unwrap();
        assert_eq!(told, None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_number_of_an_account_only_goes_up_and_only_the_one_of_that_person(pool: PgPool) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001", "12345").await;
        let (_, b) = insert_broker(&pool, CPF_B, "62900000002", "222").await;
        let agency = insert_agency(&pool, CNPJ).await;
        insert_member(&pool, agency, ana, Role::Owner).await;
        insert_member(&pool, b, ana, Role::Assistant).await;
        run(
            &pool,
            "UPDATE auth.workspaces SET suspended_at = now() WHERE kind = 'individual'",
        )
        .await;
        let context = context(pool.clone());
        let asked = [a, b, agency, Uuid::now_v7()];
        for expected in [1, 2] {
            let mut conn = pool.acquire().await.unwrap();
            raise_access_epoch(&mut conn, ana).await.unwrap();
            let epochs = context.access_epochs(&asked).await.unwrap();
            assert_eq!(epochs, [(a, expected), (b, 0), (agency, 0)].into());
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_members_of_an_account_have_names_only_when_there_is_somebody_to_tell_apart(
        pool: PgPool,
    ) {
        let (ana, a) = insert_broker(&pool, CPF_A, "62900000001", "12345").await;
        let (bia, b) = insert_broker(&pool, CPF_B, "62900000002", "222").await;
        let context = context(pool.clone());
        let of_ana = context.member_of(a, ana).await.unwrap().unwrap();
        assert_eq!(context.member_of(b, ana).await.unwrap(), None);
        run(&pool, "UPDATE auth.members SET deleted_at = now()").await;
        assert_eq!(context.member_of(a, ana).await.unwrap(), None);
        let again = insert_member(&pool, a, ana, Role::Owner).await;
        assert_eq!(context.member_of(a, ana).await.unwrap(), Some(again));
        assert_eq!(context.member_names(a).await.unwrap(), BTreeMap::new());

        let of_bia = insert_member(&pool, a, bia, Role::Assistant).await;
        let names = context.member_names(a).await.unwrap();
        let ids: Vec<Uuid> = names.into_keys().collect();
        assert_eq!(ids, [of_ana, again, of_bia]);
        assert_eq!(context.member_names(b).await.unwrap(), BTreeMap::new());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_account_searches_for_20_crecis_a_day(pool: PgPool) {
        let context = context(pool);
        let [a, b] = [Uuid::now_v7(), Uuid::now_v7()];
        let now = clock::now();
        let count = async |account: Uuid, numbers: Range<u32>, now: OffsetDateTime| {
            let numbers: Vec<String> = numbers.map(|one| format!("1{one:04}")).collect();
            let crecis: Vec<_> = numbers.iter().map(|one| ("GO", one.as_str())).collect();
            let counted = context.count_creci_searches(account, &crecis, now).await;
            counted.is_ok()
        };
        for (account, numbers, is_admitted) in [
            (a, 0..19, true),
            // One of them fits, and neither enters.
            (a, 19..21, false),
            (a, 20..21, true),
            (a, 19..20, false),
            // Searched already, but for one of the last two.
            (a, 0..19, true),
            (a, 18..20, false),
            (a, 0..0, true),
            (b, 0..21, false),
            (b, 0..20, true),
        ] {
            assert_eq!(
                count(account, numbers.clone(), now).await,
                is_admitted,
                "{numbers:?}"
            );
        }
        let written_apart = [("go ", "1.0000")];
        let again = context.count_creci_searches(a, &written_apart, now).await;
        assert!(again.is_ok());
        assert!(count(a, 30..50, now + Duration::DAY).await);
        assert!(!count(a, 0..1, now + Duration::DAY).await);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn searches_at_the_same_instant_never_pass_the_20_together(pool: PgPool) {
        let context = context(pool);
        let (a, now) = (Uuid::now_v7(), clock::now());
        let numbers: Vec<String> = (0..21).map(|one| format!("1{one:04}")).collect();
        let crecis: Vec<_> = numbers.iter().map(|one| ("GO", one.as_str())).collect();
        let search =
            |from: usize, to: usize| context.count_creci_searches(a, &crecis[from..to], now);
        search(0, 19).await.unwrap();
        // The same new one in the first two counts once; the last ones do not both fit.
        let (one, same) = tokio::join!(search(19, 20), search(19, 20));
        assert!(one.is_ok() && same.is_ok());
        let (one, same) = tokio::join!(search(20, 21), search(20, 21));
        assert!(one.is_err() && same.is_err());
    }
}
