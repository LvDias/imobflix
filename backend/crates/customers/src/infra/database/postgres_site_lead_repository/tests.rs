use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Channel};

use super::*;
use crate::application::audit::{duplicate_dismissed, lead_form_event};
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::queries::{DealFilter, DealQuery, DealSort};
use crate::application::repositories::traits::{LeadFormRepository, SiteSubmission};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactData, Lead, LeadData, LeadForm, Utm};
use crate::enterprise::value_objects::{LeadSource, LegalBasis};
use crate::infra::database::{PostgresDealQuery, PostgresLeadFormRepository};
use crate::test_support::{
    activities_of_deal, actor, encryption, insert_contact, insert_deal, lead_form_data,
    no_properties,
};

const KNOWN: &str = "62900000001";

struct Site {
    pool: PgPool,
    form: LeadForm,
    owner: Actor,
    repository: PostgresSiteLeadRepository,
}

impl Site {
    async fn new(pool: &PgPool, workspace_id: Uuid) -> Self {
        shared_kernel::migrate(pool).await.unwrap();
        let form = LeadForm::new(workspace_id, lead_form_data()).unwrap();
        let owner = Actor::new(Uuid::now_v7(), workspace_id, Vec::new(), Channel::System);
        let event = lead_form_event(&owner, AuditAction::Created, None, &form).unwrap();
        PostgresLeadFormRepository::new(pool.clone())
            .insert(Scope::everything_in(form.workspace_id()), &form, &event)
            .await
            .unwrap();
        Self {
            pool: pool.clone(),
            form,
            owner,
            repository: PostgresSiteLeadRepository::new(
                pool.clone(),
                encryption(),
                Arc::new(InMemoryPropertyDirectory::default()),
            ),
        }
    }

    fn lead(&self, whatsapp: &str, intent: LeadIntent) -> SiteLead {
        let now = clock::now();
        let workspace_id = self.form.workspace_id();
        let data = ContactData {
            source: Some(LeadSource::Site),
            legal_basis: LegalBasis::Consent,
            ..ContactData::named(
                "Visitante Inventado".into(),
                WhatsApp::parse(whatsapp).unwrap(),
                now,
            )
        };
        let contact = Contact::new(workspace_id, data, now).unwrap();
        let lead = LeadData {
            contact_id: contact.id(),
            deal_id: Uuid::nil(),
            intent,
            source: Some(LeadSource::Site),
            campaign: None,
            utm: Utm::default(),
            property_of_interest: None,
            down_payment_cents: None,
            desired_installment_cents: None,
            message: Some("Quero visitar".into()),
            received_at: now,
            external_reference: None,
        };
        SiteLead {
            is_in_agency: false,
            owner: self.owner.clone(),
            contact,
            lead: Lead::new(workspace_id, lead).unwrap(),
            property: None,
            submission: SiteSubmission {
                id: Uuid::now_v7(),
                form_id: self.form.id(),
                form_name: self.form.data().name.clone(),
                is_broker_site: false,
                consent_version: Some(1),
                page_url: "https://www.exemplo.com.br/casa".into(),
            },
        }
    }

    async fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM customers.{table} WHERE workspace_id = $1");
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(self.form.workspace_id())
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn counts(&self) -> [i64; 4] {
        [
            self.count("contacts").await,
            self.count("deals").await,
            self.count("leads").await,
            self.count("lead_submissions").await,
        ]
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_visitor_enters_at_the_top_of_novo_and_comes_back_to_the_same_deal(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let site = Site::new(&pool, workspace_id).await;
    let other = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let below = insert_deal(&pool, &[&other]).await;

    let first = site.lead("62900000002", LeadIntent::Buy);
    site.repository.receive(&first).await.unwrap();
    site.repository.receive(&first).await.unwrap();
    assert_eq!(site.counts().await, [2, 2, 1, 1]);

    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let filter = DealFilter::default();
    let page = PageRequest::default();
    let (cards, _) = query
        .list(
            Scope::everything_in(workspace_id),
            &filter,
            DealSort::Board,
            page,
        )
        .await
        .unwrap();
    assert_eq!(cards[0].customer_name, "Visitante Inventado");
    assert_eq!(cards[1].id, below.id());
    assert_eq!(cards[0].assignees, [site.owner.user_id()]);
    assert!(!cards[0].possible_duplicate);

    let again = site.lead("62900000002", LeadIntent::Buy);
    site.repository.receive(&again).await.unwrap();
    assert_eq!(site.counts().await, [2, 2, 2, 2]);
    let history = activities_of_deal(&pool, workspace_id, cards[0].id).await;
    let entries: Vec<_> = history
        .iter()
        .filter_map(|activity| match &activity.data().content {
            ActivityContent::History {
                change:
                    HistoryChange::SiteForm {
                        form_name, message, ..
                    },
                ..
            } => Some((
                activity.data().author_id,
                form_name.as_str(),
                message.as_deref(),
            )),
            _ => None,
        })
        .collect();
    let entry = (None, "Página de lançamentos", Some("Quero visitar"));
    assert_eq!(entries, [entry, entry]);

    let selling = site.lead("62900000002", LeadIntent::Sell);
    site.repository.receive(&selling).await.unwrap();
    assert_eq!(site.counts().await, [2, 3, 3, 3]);

    let consents = site
        .repository
        .list_consents(
            Scope::everything_in(workspace_id),
            cards[0].contact_id,
            page,
        )
        .await
        .unwrap();
    assert_eq!((consents.0.len(), consents.1), (3, 3));
    assert_eq!(consents.0[0].text.as_deref(), Some("Autorizo o contato."));
    let foreign = site
        .repository
        .list_consents(
            Scope::everything_in(Uuid::now_v7()),
            cards[0].contact_id,
            page,
        )
        .await;
    assert!(matches!(foreign, Err(UseCaseError::NotFound("contact"))));
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_open_deal_of_the_same_intent_is_joined_and_the_person_never_changes(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let site = Site::new(&pool, workspace_id).await;
    let known = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let deal = insert_deal(&pool, &[&known]).await;

    let stage = "UPDATE customers.deals SET stage_id = (SELECT id FROM customers.stages \
                 WHERE workspace_id = $1 AND kind = $2) WHERE id = $3";
    for (kind, deals) in [("closed", 2), ("lost", 3), ("documentation", 3)] {
        sqlx::query("UPDATE customers.deals SET deleted_at = now() WHERE id <> $1")
            .bind(deal.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(stage)
            .bind(workspace_id)
            .bind(kind)
            .bind(deal.id())
            .execute(&pool)
            .await
            .unwrap();
        let lead = site.lead(KNOWN, LeadIntent::Buy);
        site.repository.receive(&lead).await.unwrap();
        assert_eq!(site.count("deals").await, deals, "{kind}");
    }
    assert_eq!(site.count("contacts").await, 1);
    let mut conn = pool.acquire().await.unwrap();
    let stored = contacts::find(
        &mut conn,
        &encryption(),
        Scope::everything_in(workspace_id),
        known.id(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(stored == known);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_known_person_keeps_the_legal_basis_they_had(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let site = Site::new(&pool, workspace_id).await;
    insert_contact(&pool, workspace_id, "Ana Inventada").await;
    for legal_basis in ["consent", "pre_contract", "legitimate_interest"] {
        sqlx::query("UPDATE customers.contacts SET legal_basis = $1")
            .bind(legal_basis)
            .execute(&pool)
            .await
            .unwrap();
        for consent_version in [Some(1), None] {
            let mut lead = site.lead(KNOWN, LeadIntent::Buy);
            lead.submission.consent_version = consent_version;
            site.repository.receive(&lead).await.unwrap();
            let kept: Vec<String> =
                sqlx::query_scalar("SELECT legal_basis FROM customers.contacts")
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            assert_eq!(kept, [legal_basis]);
        }
    }
    assert_eq!(site.count("lead_submissions").await, 6);
}

#[sqlx::test(migrations = "./migrations")]
async fn several_people_with_the_whatsapp_give_a_marked_card_that_can_be_dismissed_once(
    pool: PgPool,
) {
    let workspace_id = Uuid::now_v7();
    let site = Site::new(&pool, workspace_id).await;
    insert_contact(&pool, workspace_id, "Ana Inventada").await;
    insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let lead = site.lead(KNOWN, LeadIntent::Buy);
    site.repository.receive(&lead).await.unwrap();
    assert_eq!(site.counts().await, [3, 1, 1, 1]);

    let marked = "SELECT id FROM customers.deals WHERE possible_duplicate";
    let deal_id: Uuid = sqlx::query_scalar(marked).fetch_one(&pool).await.unwrap();
    let events = "SELECT count(*) FROM kernel.outbox";
    let before: i64 = sqlx::query_scalar(events).fetch_one(&pool).await.unwrap();
    let foreign = Uuid::now_v7();
    let event = duplicate_dismissed(&actor(foreign, &[]), deal_id).unwrap();
    let refused = site
        .repository
        .dismiss_duplicate(Scope::everything_in(foreign), deal_id, &event)
        .await;
    assert!(matches!(refused, Err(UseCaseError::NotFound("deal"))));

    let event = duplicate_dismissed(&actor(workspace_id, &[]), deal_id).unwrap();
    for _ in 0..2 {
        site.repository
            .dismiss_duplicate(Scope::everything_in(workspace_id), deal_id, &event)
            .await
            .unwrap();
    }
    let left: Option<Uuid> = sqlx::query_scalar(marked)
        .fetch_optional(&pool)
        .await
        .unwrap();
    assert_eq!(left, None);
    let after: i64 = sqlx::query_scalar(events).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before + 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_of_another_workspace_is_never_found(pool: PgPool) {
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let site = Site::new(&pool, ana).await;
    let foreign = insert_contact(&pool, bia, "Bia Inventada").await;
    insert_deal(&pool, &[&foreign]).await;

    let lead = site.lead(KNOWN, LeadIntent::Buy);
    site.repository.receive(&lead).await.unwrap();

    assert_eq!(site.counts().await, [1, 1, 1, 1]);
    let (form_id, id) = (site.form.id(), lead.submission.id);
    assert!(site.repository.is_stored(ana, form_id, id).await.unwrap());
    assert!(!site.repository.is_stored(bia, form_id, id).await.unwrap());
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_submissions_make_one_person_one_card_and_no_repeated_lead(pool: PgPool) {
    let site = Site::new(&pool, Uuid::now_v7()).await;
    let repeated = Uuid::now_v7();
    let tasks: Vec<_> = (0..8)
        .map(|index| {
            let mut lead = site.lead(KNOWN, LeadIntent::Buy);
            if index % 2 == 0 {
                lead.submission.id = repeated;
            }
            let repository = PostgresSiteLeadRepository::new(
                pool.clone(),
                encryption(),
                Arc::new(InMemoryPropertyDirectory::default()),
            );
            tokio::spawn(async move { repository.receive(&lead).await })
        })
        .collect();
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    assert_eq!(site.counts().await, [1, 1, 5, 5]);
    // The e-mail is only of the form of the site that we host.
    assert_eq!(site.count("site_lead_notices").await, 0);
}
