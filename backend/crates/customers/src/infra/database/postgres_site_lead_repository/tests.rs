use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Channel};
use time::Duration;

use super::*;
use crate::application::audit::{contact_merged, deal_event, duplicate_dismissed, lead_form_event};
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::queries::{DealCard, DealFilter, DealQuery, DealSort};
use crate::application::repositories::traits::{
    ContactMerge, LeadFormRepository, MergeResult, PrivacyRepository, SiteSubmission,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactData, Lead, LeadData, LeadForm, Utm};
use crate::enterprise::value_objects::{LeadSource, LegalBasis};
use crate::infra::database::{
    PostgresDealQuery, PostgresLeadFormRepository, PostgresPrivacyRepository,
};
use crate::test_support::{
    activities_of_deal, actor, broker, encryption, insert_contact, insert_deal, lead_form_data,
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

struct NewLeads {
    query: PostgresDealQuery,
    pool: PgPool,
    workspace_id: Uuid,
}

impl NewLeads {
    async fn cards(&self) -> Vec<DealCard> {
        self.cards_of(Scope::everything_in(self.workspace_id)).await
    }

    async fn cards_of(&self, scope: Scope) -> Vec<DealCard> {
        let filter = DealFilter {
            new_since: Some(clock::now() - Duration::days(7)),
            ..DealFilter::default()
        };
        let page = PageRequest::default();
        let sort = DealSort::LongestWaiting;
        let (cards, totals) = self.query.list(scope, &filter, sort, page).await.unwrap();
        assert_eq!(totals.total, cards.len() as u64);
        cards
    }

    async fn seen_by(&self, scope: Scope) -> Vec<(Uuid, OffsetDateTime)> {
        self.cards_of(scope)
            .await
            .iter()
            .map(|card| (card.id, card.waiting_since.unwrap()))
            .collect()
    }

    async fn ids(&self) -> Vec<Uuid> {
        let seen = self.seen_by(Scope::everything_in(self.workspace_id)).await;
        seen.into_iter().map(|(id, _)| id).collect()
    }

    async fn run(&self, sql: &str, deal_id: Uuid) {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .bind(self.workspace_id)
            .bind(deal_id)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn wrote(&self, days_ago: i32, lead: &SiteLead) {
        sqlx::query(
            "UPDATE customers.leads SET received_at = now() - make_interval(days => $1) \
             WHERE id = (SELECT lead_id FROM customers.lead_submissions WHERE submission_id = $2)",
        )
        .bind(days_ago)
        .bind(lead.submission.id)
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

async fn new_leads(pool: &PgPool) -> (Site, NewLeads) {
    let workspace_id = Uuid::now_v7();
    let site = Site::new(pool, workspace_id).await;
    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let pool = pool.clone();
    (
        site,
        NewLeads {
            query,
            pool,
            workspace_id,
        },
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn a_lead_is_new_until_somebody_acts_on_the_deal_or_the_person(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    // Registered by a person: never of this list.
    let typed = insert_contact(&pool, new.workspace_id, "Ana Inventada").await;
    insert_deal(&pool, &[&typed]).await;
    let lead = site.lead("62900000002", LeadIntent::Buy);
    site.repository.receive(&lead).await.unwrap();
    let [deal] = new.ids().await[..] else {
        panic!("one new lead");
    };

    let activity = |target: &str, kind: &str, created: &str| {
        format!(
            "INSERT INTO customers.activities (id, workspace_id, {target}_id, kind, occurred_at, created_at, updated_at) \
             SELECT gen_random_uuid(), $1, p.{target}_id, '{kind}', now() - interval '3 days', {created}, now() \
             FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = $2"
        )
    };
    let follow_up = |created: &str, completed: &str| {
        format!(
            "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, assignee_id, action, due_on, \
             completed_at, created_at, updated_at) SELECT gen_random_uuid(), $1, p.contact_id, \
             gen_random_uuid(), 'Ligar', current_date, {completed}, {created}, now() \
             FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = $2"
        )
    };
    let (before, after) = ("now() - interval '1 day'", "now() + interval '1 minute'");
    for (sql, ends) in [
        (activity("deal", "value_changed", after), false),
        (activity("deal", "assignee_added", after), false),
        (activity("deal", "note", before), false),
        // Noted now, with the hour of three days ago.
        (activity("deal", "call", after), true),
        (activity("contact", "message", after), true),
        (activity("deal", "stage_changed", after), true),
        (follow_up(before, "NULL"), false),
        (follow_up(before, after), true),
        (follow_up(after, "NULL"), true),
    ] {
        new.run(&sql, deal).await;
        assert_eq!(new.ids().await.is_empty(), ends, "{sql}");
        for table in ["activities", "follow_ups"] {
            let sql = format!(
                "UPDATE customers.{table} SET deleted_at = now() WHERE workspace_id = $1 \
                 AND $2::uuid IS NOT NULL"
            );
            new.run(&sql, deal).await;
        }
        assert_eq!(new.ids().await, [deal]);
    }

    for (out, back) in [
        (
            "deals SET deleted_at = now() WHERE workspace_id = $1 AND id = $2",
            "deals SET deleted_at = NULL WHERE workspace_id = $1 AND id = $2",
        ),
        (
            "contacts SET deleted_at = now() WHERE workspace_id = $1 AND $2::uuid IS NOT NULL",
            "contacts SET deleted_at = NULL WHERE workspace_id = $1 AND $2::uuid IS NOT NULL",
        ),
        (
            "contacts SET transferred_at = now() WHERE workspace_id = $1 AND $2::uuid IS NOT NULL",
            "contacts SET transferred_at = NULL WHERE workspace_id = $1 AND $2::uuid IS NOT NULL",
        ),
        (
            "deals SET loss_reason = 'gave_up', stage_id = (SELECT id FROM customers.stages \
             WHERE workspace_id = $1 AND kind = 'lost') WHERE id = $2",
            "deals SET loss_reason = NULL, stage_id = (SELECT id FROM customers.stages \
             WHERE workspace_id = $1 AND kind = 'new') WHERE id = $2",
        ),
    ] {
        new.run(&format!("UPDATE customers.{out}"), deal).await;
        assert!(new.ids().await.is_empty(), "{out}");
        new.run(&format!("UPDATE customers.{back}"), deal).await;
        assert_eq!(new.ids().await, [deal]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_follow_up_of_one_deal_keeps_the_lead_of_the_other_deal_of_the_person(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    for intent in [LeadIntent::Buy, LeadIntent::Sell] {
        let lead = site.lead("62900000002", intent);
        site.repository.receive(&lead).await.unwrap();
    }
    assert_eq!(site.count("contacts").await, 1);
    let [purchase, sale] = new.ids().await[..] else {
        panic!("a purchase and a sale");
    };
    let brokers = [purchase, sale].map(|deal| (deal, broker(new.workspace_id)));
    for (deal, who) in &brokers {
        sqlx::query("UPDATE customers.deal_assignees SET user_id = $1 WHERE deal_id = $2")
            .bind(who.user_id())
            .bind(deal)
            .execute(&pool)
            .await
            .unwrap();
    }
    let (before, after) = ("now() - interval '1 day'", "now() + interval '1 minute'");
    for (created, completed) in [(after, "NULL"), (before, after)] {
        let sql = format!(
            "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, \
             due_on, completed_at, created_at, updated_at) SELECT gen_random_uuid(), $1, p.contact_id, \
             p.deal_id, gen_random_uuid(), 'Ligar', current_date, {completed}, {created}, now() \
             FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = $2"
        );
        new.run(&sql, purchase).await;
        assert_eq!(new.ids().await, [sale]);
        for (deal, who) in &brokers {
            let seen = new.seen_by(Scope::from(who)).await;
            assert_eq!(seen.len(), usize::from(*deal == sale));
        }
        let sql = "UPDATE customers.follow_ups SET deleted_at = now() WHERE workspace_id = $1 AND deal_id = $2";
        new.run(sql, purchase).await;
        assert_eq!(new.ids().await, [purchase, sale]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_name_is_of_who_wrote_and_not_of_the_main_customer(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    let main = insert_contact(&pool, new.workspace_id, "Ana Inventada").await;
    sqlx::query("UPDATE customers.contacts SET whatsapp = '+5562900000009' WHERE id = $1")
        .bind(main.id())
        .execute(&pool)
        .await
        .unwrap();
    let writer = insert_contact(&pool, new.workspace_id, "Bia Inventada").await;
    let deal = insert_deal(&pool, &[&main, &writer]).await;
    for (role, intent) in [("co_buyer", LeadIntent::Buy), ("seller", LeadIntent::Sell)] {
        sqlx::query("UPDATE customers.deal_parties SET role = $1 WHERE contact_id = $2")
            .bind(role)
            .bind(writer.id())
            .execute(&pool)
            .await
            .unwrap();
        let lead = site.lead(KNOWN, intent);
        site.repository.receive(&lead).await.unwrap();
        let [card] = &new.cards().await[..] else {
            panic!("one deal");
        };
        assert_eq!(card.id, deal.id());
        assert_eq!(card.customer_name, "Ana Inventada");
        assert_eq!(card.waiting_name.as_deref(), Some("Bia Inventada"));
        let sql = "UPDATE customers.leads SET deleted_at = now() WHERE workspace_id = $1 AND deal_id = $2";
        new.run(sql, deal.id()).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_merge_keeps_the_new_lead_under_the_record_that_stays(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    let kept = insert_contact(&pool, new.workspace_id, "Carla Inventada").await;
    let lead = site.lead("62900000002", LeadIntent::Buy);
    site.repository.receive(&lead).await.unwrap();
    let deal = new.ids().await;

    let after = kept.merged_with(&lead.contact).unwrap();
    let merged = PostgresPrivacyRepository::new(pool.clone(), encryption(), no_properties())
        .merge(ContactMerge {
            scope: Scope::everything_in(new.workspace_id),
            before: &kept,
            after: &after,
            removed: &lead.contact,
            author_id: site.owner.user_id(),
            audit: &|member| contact_merged(&site.owner, &kept, &after, &lead.contact, member),
            deal_audit: &|before, after| {
                deal_event(&site.owner, AuditAction::Updated, Some(before), after)
            },
        })
        .await;
    assert!(matches!(merged.unwrap(), MergeResult::Merged));

    assert_eq!(new.ids().await, deal);
    let [card] = &new.cards().await[..] else {
        panic!("one new lead");
    };
    assert_eq!(card.waiting_name.as_deref(), Some("Carla Inventada"));
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, kind, occurred_at, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'call', now(), now() + interval '1 minute', now())",
    )
    .bind(new.workspace_id)
    .bind(kept.id())
    .execute(&pool)
    .await
    .unwrap();
    assert!(new.ids().await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn who_waits_longest_is_first_until_the_days_of_a_stopped_deal(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    let leads = ["62900000002", "62900000003", "62900000004"]
        .map(|whatsapp| site.lead(whatsapp, LeadIntent::Buy));
    for (lead, days_ago) in leads.iter().zip([1, 6, 8]) {
        site.repository.receive(lead).await.unwrap();
        new.wrote(days_ago, lead).await;
    }
    let everything = Scope::everything_in(new.workspace_id);
    let days = async || -> Vec<i64> {
        let seen = new.seen_by(everything).await;
        let waited = seen.iter().map(|(_, since)| clock::now() - *since);
        waited.map(|time| time.whole_days()).collect()
    };
    assert_eq!(days().await, [6, 1]);

    // Wrote again: back in the list, waiting since the first time.
    let again = site.lead("62900000004", LeadIntent::Buy);
    site.repository.receive(&again).await.unwrap();
    assert_eq!(days().await, [8, 6, 1]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_lead_is_seen_only_by_who_sees_the_deal(pool: PgPool) {
    let (site, new) = new_leads(&pool).await;
    let lead = site.lead("62900000002", LeadIntent::Buy);
    site.repository.receive(&lead).await.unwrap();
    let everything = Scope::everything_in(new.workspace_id);
    let [(deal, _)] = new.seen_by(everything).await[..] else {
        panic!("one new lead");
    };
    let elsewhere = Scope::everything_in(Uuid::now_v7());
    assert!(new.seen_by(elsewhere).await.is_empty());

    let who = broker(new.workspace_id);
    assert!(new.seen_by(Scope::from(&who)).await.is_empty());
    sqlx::query("UPDATE customers.deal_assignees SET user_id = $1 WHERE deal_id = $2")
        .bind(who.user_id())
        .bind(deal)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(new.seen_by(Scope::from(&who)).await.len(), 1);
}
