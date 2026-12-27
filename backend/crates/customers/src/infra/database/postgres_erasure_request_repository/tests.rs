use std::sync::Arc;

use shared_kernel::{Actor, InMemoryStorage, Storage};
use time::Duration;

use super::super::erasure::refuse_open_erasure;
use super::super::{PostgresContactRepository, PostgresPrivacyRepository, contacts};
use super::*;
use crate::application::audit::{
    contact_restored, erasure_document_opened, erasure_request_event, erasure_settled,
};
use crate::application::ports::fakes::{FakePasswordCheck, InMemoryMemberDirectory, PASSWORD};
use crate::application::repositories::traits::{
    ContactRepository, ErasureAttachment, PrivacyRepository, RefusalDetail,
};
use crate::application::usecases::erasure::answer::{
    AnswerErasureRequest, AnswerErasureUseCase, ErasureReply,
};
use crate::application::usecases::erasure::request::{
    ErasureAttempt, RequestErasureRequest, RequestErasureUseCase,
};
use crate::application::usecases::erasure::settle::SettleErasuresUseCase;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{Origin, Ownership};
use crate::test_support::{
    actor, broker, encryption, full_contact_data, holds_by_id, insert_contact, insert_deal,
};

struct Scene {
    pool: PgPool,
    repository: PostgresErasureRequestRepository,
    contact_id: Uuid,
    ana: Actor,
    bia: Actor,
}

async fn scene(pool: PgPool, ownership: Ownership) -> Scene {
    shared_kernel::migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let bia = broker(workspace_id);
    let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership,
        member_id: bia.agency_member_id().unwrap(),
    };
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, Some(origin))
        .await
        .unwrap();
    Scene {
        repository: PostgresErasureRequestRepository::new(
            pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        ),
        contact_id: contact.id(),
        ana: manager(workspace_id),
        bia,
        pool,
    }
}

fn manager(workspace_id: Uuid) -> Actor {
    actor(workspace_id, &["customer:read_all", "customer:manage"]).in_agency(Uuid::now_v7())
}

fn file() -> ErasureAttachment {
    ErasureAttachment {
        storage_key: format!("erasure-requests/{}.pdf", Uuid::now_v7()),
        sha256: [7; 32],
    }
}

fn contest() -> ErasureAnswer {
    ErasureAnswer::Contest {
        reason: "Ela não pediu isso.".into(),
        saw_document: false,
    }
}

impl Scene {
    async fn open(
        &self,
        who: &Actor,
        target: ErasureTarget,
        attachment: Option<ErasureAttachment>,
        now: OffsetDateTime,
    ) -> Result<Uuid, String> {
        let people = AccountPeople::default();
        let request = NewErasureRequest {
            author_id: who.user_id(),
            contact_id: self.contact_id,
            target,
            reason: "A pessoa pediu por escrito.",
            attachment,
            shown: &Default::default(),
            people: &people,
        };
        let audit = |change| erasure_request_event(who, "open", change);
        match self
            .repository
            .open(who.into(), request, now, &audit)
            .await
            .map_err(told)?
        {
            OpenErasure::Opened(id) => Ok(id),
            OpenErasure::Retained(from) => Err(from.closed_on.to_string()),
        }
    }

    async fn answer(
        &self,
        who: &Actor,
        id: Uuid,
        answer: ErasureAnswer,
        now: OffsetDateTime,
    ) -> Result<(), String> {
        let audit = |change| erasure_request_event(who, "answer", change);
        let answered = self.repository.answer(who.into(), id, answer, now, &audit);
        answered.await.map_err(told)
    }

    async fn sent_file(&self, storage_key: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, \
             storage_key, content_type, size_bytes, created_at, updated_at, sender_member_id) \
             VALUES ($1, $2, $3, 'identity', 'rg.pdf', $4, 'application/pdf', 1, now(), now(), $5)",
        )
        .bind(id)
        .bind(self.ana.workspace_id())
        .bind(self.contact_id)
        .bind(storage_key)
        .bind(self.bia.agency_member_id())
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn due(&self, now: OffsetDateTime) -> Vec<Uuid> {
        let due = self.repository.list_due(now).await.unwrap();
        due.into_iter().map(|due| due.id).collect()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

fn told(error: UseCaseError) -> String {
    match error {
        UseCaseError::Refused(message) => message,
        error => error.status().as_u16().to_string(),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_neither_opens_nor_answers(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let [stranger, of_broker] = [manager(Uuid::now_v7()), broker(Uuid::now_v7())];
    let whole = ErasureTarget::Contact;

    let refused = scene.open(&stranger, whole, None, now).await;
    assert_eq!(refused, Err("404".into()));
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    for (who, answer) in [
        (&stranger, ErasureAnswer::Cancel),
        (&stranger, ErasureAnswer::Attach(file())),
        (&of_broker, contest()),
    ] {
        assert_eq!(
            scene.answer(who, id, answer, now).await,
            Err("404".to_string())
        );
    }
    scene.answer(&scene.bia, id, contest(), now).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_agency_asks_and_only_the_broker_contests(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, bia) = (&scene.ana, &scene.bia);
    let caio = broker(ana.workspace_id());
    let now = clock::now();
    let whole = ErasureTarget::Contact;

    assert_eq!(
        scene.open(bia, whole, None, now).await,
        Err("403".to_string())
    );
    let id = scene.open(ana, whole, None, now).await.unwrap();
    assert_eq!(
        scene.open(ana, whole, None, now).await,
        Err(ALREADY_OPEN.to_string())
    );
    for (who, answer, status) in [
        (ana, contest(), "403"),
        (bia, ErasureAnswer::Cancel, "403"),
        (bia, ErasureAnswer::Attach(file()), "403"),
        (&caio, contest(), "404"),
    ] {
        assert_eq!(
            scene.answer(who, id, answer, now).await,
            Err(status.to_string())
        );
    }
    scene.answer(bia, id, contest(), now).await.unwrap();
    let again = scene.answer(bia, id, contest(), now).await;
    assert_eq!(again, Err(ALREADY_CONTESTED.to_string()));
    let attach = || ErasureAnswer::Attach(file());
    scene.answer(ana, id, attach(), now).await.unwrap();
    let again = scene.answer(ana, id, attach(), now).await;
    assert_eq!(again, Err(ALREADY_ATTACHED.to_string()));
    scene
        .answer(ana, id, ErasureAnswer::Cancel, now)
        .await
        .unwrap();
    let late = scene.answer(ana, id, ErasureAnswer::Cancel, now).await;
    assert_eq!(late, Err(NO_LONGER_OPEN.to_string()));

    let told: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT kind, member_id FROM customers.owner_notices ORDER BY id")
            .fetch_all(&scene.pool)
            .await
            .unwrap();
    let [ana, bia] = [ana, bia].map(|who| who.agency_member_id().unwrap());
    let expected = [
        ("erasure_requested", bia),
        ("erasure_contested", ana),
        ("erasure_attached", bia),
        ("erasure_cancelled", bia),
    ];
    assert_eq!(told, expected.map(|(kind, who)| (kind.to_string(), who)));
    let leaked = "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%pediu%'";
    assert_eq!(scene.count(leaked).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_late_answer_is_refused_even_when_the_routine_is_behind(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, bia) = (&scene.ana, &scene.bia);
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let id = scene.open(ana, whole, None, now).await.unwrap();
    let terms = ErasureTerms::starting(now, false);
    let days = (terms.contest_until - clock::business_date(now)).whole_days();

    let too_late = now + Duration::days(days + 1);
    let refused = scene.answer(bia, id, contest(), too_late).await;
    assert_eq!(refused, Err(TOO_LATE_TO_CONTEST.to_string()));
    let last = now + Duration::days(days);
    scene.answer(bia, id, contest(), last).await.unwrap();
    let until = terms.contested(last).attach_until.unwrap();
    let left = (until - clock::business_date(last)).whole_days();
    let too_late = last + Duration::days(left + 1);
    let refused = scene
        .answer(ana, id, ErasureAnswer::Attach(file()), too_late)
        .await;
    assert_eq!(refused, Err(TOO_LATE_TO_ATTACH.to_string()));

    sqlx::query("UPDATE customers.erasure_requests SET status = 'fallen', closed_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    let again = scene.open(ana, whole, None, too_late).await;
    assert_eq!(again, Err(NEEDS_THE_DOCUMENT.to_string()));
    scene
        .open(ana, whole, Some(file()), too_late)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn one_item_needs_a_request_only_when_the_broker_recorded_it(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let ana = &scene.ana;
    let now = clock::now();
    let rg = ErasureTarget::Block(DataBlock::Rg);
    sqlx::query("DELETE FROM customers.contact_data_facts")
        .execute(&scene.pool)
        .await
        .unwrap();
    for target in [rg, ErasureTarget::File(Uuid::now_v7())] {
        let refused = scene.open(ana, target, None, now).await;
        assert_eq!(refused, Err(NOT_NEEDED.to_string()));
    }

    let sender = scene.bia.agency_member_id().unwrap();
    sqlx::query(
        "INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at) \
         VALUES ($1, $2, 'rg', $3, now())",
    )
    .bind(ana.workspace_id())
    .bind(scene.contact_id)
    .bind(sender)
    .execute(&scene.pool)
    .await
    .unwrap();
    let sent = scene.sent_file("contact-documents/a.pdf").await;
    for target in [rg, ErasureTarget::File(sent), ErasureTarget::Contact] {
        scene.open(ana, target, None, now).await.unwrap();
        let again = scene.open(ana, target, None, now).await;
        assert_eq!(again, Err(ALREADY_OPEN.to_string()));
    }
    let emails = "SELECT count(*) FROM customers.erasure_request_emails";
    assert_eq!(scene.count(emails).await, 1, "one per customer per day");
    let next_day = now + Duration::DAY;
    let open = "SELECT count(*) FROM customers.erasure_requests WHERE status = 'open'";
    assert_eq!(scene.count(open).await, 3);
    sqlx::query("UPDATE customers.erasure_requests SET status = 'applied', closed_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    scene.open(ana, rg, None, next_day).await.unwrap();
    assert_eq!(scene.count(emails).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_customer_of_the_agency_needs_no_request(pool: PgPool) {
    let scene = scene(pool, Ownership::Agency).await;
    let refused = scene
        .open(&scene.ana, ErasureTarget::Contact, None, clock::now())
        .await;
    assert_eq!(refused, Err(NOT_NEEDED.to_string()));
}

impl Scene {
    async fn settle(&self, id: Uuid, now: OffsetDateTime) -> Option<SettledErasure> {
        let people = AccountPeople::default();
        let settled = self.repository.settle(id, &people, now, &erasure_settled);
        settled.await.unwrap()
    }

    async fn status(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM customers.erasure_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn run(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    /// The first moment in which the days to contest are over.
    fn after_contest(now: OffsetDateTime) -> OffsetDateTime {
        let terms = ErasureTerms::starting(now, false);
        now + (terms.contest_until - clock::business_date(now)) + Duration::DAY
    }
}

const ERASED: &str = "SELECT count(*) FROM customers.contacts WHERE anonymized_at IS NOT NULL";

#[sqlx::test(migrations = "./migrations")]
async fn uncontested_it_is_erased_once_after_the_term_even_if_removed(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    let due = Scene::after_contest(now);
    let last = due - Duration::DAY;
    assert!(scene.due(last).await.is_empty());
    assert_eq!(scene.settle(id, last).await, None);
    assert_eq!(scene.count(ERASED).await, 0);

    scene
        .run("UPDATE customers.contacts SET deleted_at = now()")
        .await;
    assert_eq!(scene.due(due).await, [id]);
    let [one, other] = [scene.settle(id, due), scene.settle(id, due)];
    let (one, other) = tokio::join!(one, other);
    let settled = one.xor(other).expect("only one of the two erases");
    assert_eq!(settled.status, ErasureStatus::Applied);
    assert_eq!(settled.asked_by, scene.ana.user_id());
    assert_eq!(scene.count(ERASED).await, 1);
    let reasons = "SELECT count(*) FROM customers.erasure_requests WHERE reason IS NOT NULL";
    assert_eq!(scene.count(reasons).await, 0);
    let audited = "SELECT count(*) FROM kernel.outbox WHERE payload->>'channel' = 'system' \
         AND payload->>'action' = 'deleted' AND payload->'changes'->>'erasure_request' = 'applied'";
    assert_eq!(scene.count(audited).await, 1);
    let told = "SELECT count(*) FROM customers.owner_notices \
         WHERE kind = 'erasure_applied' AND actor_member_id IS NULL";
    assert_eq!(scene.count(told).await, 2);
    assert!(scene.due(due).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_routine_holds_the_merged_records_too_by_id(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let ids = [Uuid::from_u128(1), scene.contact_id];
    let gone = insert_contact(&scene.pool, scene.ana.workspace_id(), "Carla Exemplo").await;
    let merge = "UPDATE customers.contacts SET id = $2, merged_into_id = $3, deleted_at = now() WHERE id = $1";
    sqlx::query(merge)
        .bind(gone.id())
        .bind(ids[0])
        .bind(ids[1])
        .execute(&scene.pool)
        .await
        .unwrap();
    let now = clock::now();
    let due = Scene::after_contest(now);
    for target in [
        ErasureTarget::Block(DataBlock::Address),
        ErasureTarget::Contact,
    ] {
        let id = scene.open(&scene.ana, target, None, now).await.unwrap();
        let settled = holds_by_id(&scene.pool, &ids, scene.settle(id, due)).await;
        assert_eq!(settled.unwrap().status, ErasureStatus::Applied);
    }
    assert_eq!(scene.count(ERASED).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn contested_it_warns_once_and_falls_without_the_document(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    scene.answer(&scene.bia, id, contest(), now).await.unwrap();
    let until = ErasureTerms::starting(now, false).contested(now);
    let last = now + (until.attach_until.unwrap() - clock::business_date(now));
    for _ in 0..2 {
        assert_eq!(scene.settle(id, last).await, None);
    }
    let warned = "SELECT count(*) FROM customers.owner_notices WHERE kind = 'erasure_term_ending'";
    assert_eq!(scene.count(warned).await, 1);
    let settled = scene.settle(id, last + Duration::DAY).await.unwrap();
    assert_eq!(settled.status, ErasureStatus::Fallen);
    assert_eq!(scene.count(ERASED).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn contested_with_the_document_it_is_erased(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    scene.answer(&scene.bia, id, contest(), now).await.unwrap();
    let attach = ErasureAnswer::Attach(file());
    scene.answer(&scene.ana, id, attach, now).await.unwrap();
    assert_eq!(scene.settle(id, now).await, None);
    let settled = scene.settle(id, Scene::after_contest(now)).await.unwrap();
    assert_eq!(settled.status, ErasureStatus::Applied);
    assert_eq!(scene.count(ERASED).await, 1);
    let kept = "SELECT count(*) FROM customers.erasure_requests WHERE attachment_key IS NOT NULL";
    assert_eq!(scene.count(kept).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn one_block_goes_with_what_was_kept_of_it_and_the_rest_stays(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let bia = scene.bia.agency_member_id().unwrap();
    scene.run("DELETE FROM customers.contact_data_facts").await;
    for block in ["rg", "profession"] {
        sqlx::query(
            "INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at) \
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(scene.ana.workspace_id())
        .bind(scene.contact_id)
        .bind(block)
        .bind(bia)
        .execute(&scene.pool)
        .await
        .unwrap();
    }
    let rg = ErasureTarget::Block(DataBlock::Rg);
    let id = scene.open(&scene.ana, rg, None, now).await.unwrap();
    scene.settle(id, Scene::after_contest(now)).await.unwrap();
    let row: (bool, bool, bool) = sqlx::query_as(
        "SELECT rg IS NULL AND rg_issuer IS NULL, profession IS NOT NULL, document IS NOT NULL \
         FROM customers.contacts",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(row, (true, true, true));
    let facts: Vec<String> = sqlx::query_scalar("SELECT block FROM customers.contact_data_facts")
        .fetch_all(&scene.pool)
        .await
        .unwrap();
    assert_eq!(facts, ["profession"]);
    assert_eq!(scene.status(id).await, "applied");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deal_closed_meanwhile_keeps_the_data_until_the_law_allows(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    let due = Scene::after_contest(now);
    let closed_on = clock::business_date(now);
    let mut conn = scene.pool.acquire().await.unwrap();
    let everything = Scope::everything_in(scene.ana.workspace_id());
    let contact = contacts::find(&mut conn, &encryption(), everything, scene.contact_id)
        .await
        .unwrap()
        .unwrap();
    let deal = insert_deal(&scene.pool, &[&contact]).await;
    sqlx::query("UPDATE customers.deals SET closed_on = $2, closing_id = id WHERE id = $1")
        .bind(deal.id())
        .bind(closed_on)
        .execute(&scene.pool)
        .await
        .unwrap();

    assert_eq!(scene.settle(id, due).await, None);
    assert_eq!(scene.count(ERASED).await, 0);
    assert_eq!(scene.due(due).await, [id], "what keeps it may change");
    let written = "SELECT (SELECT count(*) FROM customers.erasure_requests) \
         + (SELECT count(*) FROM customers.owner_notices) \
         + (SELECT count(*) FROM customers.erasure_request_emails)";
    let before = scene.count(written).await;
    let sent = scene.sent_file("contact-documents/a.pdf").await;
    let kept = Err(closed_on.to_string());
    for target in [whole, ErasureTarget::File(sent)] {
        assert_eq!(scene.open(&scene.ana, target, None, due).await, kept);
    }
    assert_eq!(scene.count(written).await, before);
    scene.run("DELETE FROM customers.contact_documents").await;
    scene
        .run("UPDATE customers.deals SET deleted_at = now()")
        .await;
    let contacts = PostgresContactRepository::new(
        scene.pool.clone(),
        encryption(),
        crate::test_support::no_properties(),
    );
    let change = ErasureChange {
        request_id: id,
        contact_id: scene.contact_id,
        target: whole,
    };
    let removed = erasure_request_event(&scene.bia, "test", change).unwrap();
    let bia: Scope = (&scene.bia).into();
    contacts
        .remove(
            bia,
            scene.contact_id,
            RefusalDetail::WithoutRentals,
            removed,
        )
        .await
        .unwrap();
    let from = retention::may_erase_from(closed_on);
    let allowed = now + (from - closed_on);
    assert_eq!(scene.due(allowed).await, [id]);
    let settled = scene.settle(id, allowed).await.unwrap();
    assert_eq!(settled.status, ErasureStatus::Applied);
    assert_eq!(scene.count(ERASED).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_open_request_holds_the_record_even_from_who_brought_it(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let contacts = PostgresContactRepository::new(
        scene.pool.clone(),
        encryption(),
        crate::test_support::no_properties(),
    );
    let bia: Scope = (&scene.bia).into();
    let id = scene.open(&scene.ana, whole, None, now).await.unwrap();
    let event = || {
        let change = ErasureChange {
            request_id: id,
            contact_id: scene.contact_id,
            target: whole,
        };
        erasure_request_event(&scene.bia, "test", change).unwrap()
    };
    let refused = contacts
        .remove(
            bia,
            scene.contact_id,
            RefusalDetail::WithoutRentals,
            event(),
        )
        .await;
    assert!(told(refused.unwrap_err()).starts_with("Há um pedido aberto"));
    let mut conn = scene.pool.acquire().await.unwrap();
    let ids = [Uuid::now_v7(), scene.contact_id];
    let workspace_id = scene.ana.workspace_id();
    let refused = refuse_open_erasure(&mut conn, workspace_id, &ids, true).await;
    assert_eq!(refused.unwrap_err().status(), 409);

    let cancel = ErasureAnswer::Cancel;
    scene.answer(&scene.ana, id, cancel, now).await.unwrap();
    contacts
        .remove(
            bia,
            scene.contact_id,
            RefusalDetail::WithoutRentals,
            event(),
        )
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn cancelling_after_a_contest_does_not_start_over_without_the_document(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now, whole) = (&scene.ana, clock::now(), ErasureTarget::Contact);
    let id = scene.open(ana, whole, None, now).await.unwrap();
    let cancel = || ErasureAnswer::Cancel;
    scene.answer(ana, id, cancel(), now).await.unwrap();
    let id = scene.open(ana, whole, None, now).await.unwrap();
    scene.answer(&scene.bia, id, contest(), now).await.unwrap();
    scene.answer(ana, id, cancel(), now).await.unwrap();

    let refused = scene.open(ana, whole, None, now).await;
    assert_eq!(refused, Err(NEEDS_THE_DOCUMENT.to_string()));
    let id = scene.open(ana, whole, Some(file()), now).await.unwrap();
    scene.answer(ana, id, cancel(), now).await.unwrap();
    let kept = "SELECT count(*) FROM customers.erasure_requests WHERE attachment_key IS NOT NULL \
         OR attachment_sha256 IS NOT NULL OR attached_at IS NOT NULL";
    assert_eq!(
        scene.count(kept).await,
        0,
        "a request that did not go on keeps no document"
    );
    let audit = |change| erasure_document_opened(ana, change);
    let opened = scene.repository.open_attachment(ana.into(), id, &audit);
    assert!(matches!(opened.await, Err(UseCaseError::NotFound(_))));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_contest_that_did_not_read_about_the_document_is_a_conflict(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let id = scene
        .open(ana, ErasureTarget::Contact, None, now)
        .await
        .unwrap();
    let attach = ErasureAnswer::Attach(file());
    scene.answer(ana, id, attach, now).await.unwrap();
    let blind = scene.answer(&scene.bia, id, contest(), now).await;
    assert_eq!(blind, Err("409".to_string()));
    let contested =
        "SELECT count(*) FROM customers.erasure_requests WHERE contested_at IS NOT NULL";
    assert_eq!(scene.count(contested).await, 0);
    let aware = ErasureAnswer::Contest {
        reason: "Ela não pediu isso.".into(),
        saw_document: true,
    };
    scene.answer(&scene.bia, id, aware, now).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn erasing_the_customer_ends_every_other_request(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let whole = scene
        .open(ana, ErasureTarget::Contact, None, now)
        .await
        .unwrap();
    let sent = scene.sent_file("contact-documents/a.pdf").await;
    let later = now + Duration::days(2);
    let item = ErasureTarget::File(sent);
    let item = scene.open(ana, item, Some(file()), later).await.unwrap();
    let other = scene.sent_file("contact-documents/b.pdf").await;
    let other = ErasureTarget::File(other);
    let other = scene.open(ana, other, None, later).await.unwrap();
    let contested = scene.answer(&scene.bia, other, contest(), later).await;
    contested.unwrap();
    let due = Scene::after_contest(now);
    let settled = scene.settle(whole, due).await.unwrap();
    let mut ended = settled.erased.erasure_request_ids;
    ended.sort_unstable();
    assert_eq!(ended, [item, other]);
    assert_eq!(scene.status(other).await, "cancelled");

    assert_eq!(scene.status(whole).await, "applied");
    assert_eq!(scene.status(item).await, "cancelled");
    let late = scene.answer(&scene.bia, item, contest(), due).await;
    assert_eq!(late, Err(NO_LONGER_OPEN.to_string()));
    let text = "SELECT count(*) FROM customers.erasure_requests \
         WHERE reason IS NOT NULL OR contest_reason IS NOT NULL OR attachment_key IS NOT NULL";
    assert_eq!(scene.count(text).await, 0);
    let after = due + Duration::days(30);
    assert!(scene.due(after).await.is_empty());
    let fell = "SELECT count(*) FROM customers.owner_notices WHERE kind = 'erasure_fallen'";
    assert_eq!(scene.count(fell).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn one_file_leaves_the_record_and_the_bucket_and_the_others_stay(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let workspace_id = ana.workspace_id();
    let [gone, kept] = ["contact-documents/a.pdf", "contact-documents/b.pdf"];
    let storage = Arc::new(InMemoryStorage::default());
    for key in [gone, kept] {
        let stored = storage.put(workspace_id, key, vec![1], "application/pdf");
        stored.await.unwrap();
    }
    let sent = scene.sent_file(gone).await;
    scene.sent_file(kept).await;
    let target = ErasureTarget::File(sent);
    let id = scene.open(ana, target, None, now).await.unwrap();
    let routine = SettleErasuresUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            scene.pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        )),
        members: Arc::new(InMemoryMemberDirectory::default()),
        storage: storage.clone(),
    };
    routine.handle(now).await.unwrap();
    assert!(storage.get(workspace_id, gone).is_some());
    routine.handle(Scene::after_contest(now)).await.unwrap();

    assert_eq!(scene.status(id).await, "applied");
    assert!(storage.get(workspace_id, gone).is_none());
    assert!(storage.get(workspace_id, kept).is_some());
    let live: Vec<String> = sqlx::query_scalar(
        "SELECT storage_key FROM customers.contact_documents WHERE deleted_at IS NULL",
    )
    .fetch_all(&scene.pool)
    .await
    .unwrap();
    assert_eq!(live, [kept]);
    let emptied = "SELECT count(*) FROM customers.contact_documents WHERE file_name = ''";
    assert_eq!(scene.count(emptied).await, 1);
    assert_eq!(scene.count(ERASED).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_that_fails_does_not_hold_the_others(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let now = clock::now();
    let whole = ErasureTarget::Contact;
    let failing = scene.open(&scene.ana, whole, None, now).await.unwrap();
    let other = self::scene(scene.pool.clone(), Ownership::Broker).await;
    let next = other.open(&other.ana, whole, None, now).await.unwrap();
    for sql in [
        "CREATE FUNCTION public.refuse() RETURNS trigger LANGUAGE plpgsql AS \
         'BEGIN RAISE EXCEPTION ''broken''; END'",
        "CREATE TRIGGER broken BEFORE UPDATE ON customers.contacts FOR EACH ROW \
         WHEN (OLD.anonymized_at IS NULL AND OLD.version = 1 AND NEW.anonymized_at IS NOT NULL \
         AND OLD.notes = 'broken') EXECUTE FUNCTION public.refuse()",
    ] {
        scene.run(sql).await;
    }
    sqlx::query("UPDATE customers.contacts SET notes = 'broken' WHERE id = $1")
        .bind(scene.contact_id)
        .execute(&scene.pool)
        .await
        .unwrap();
    let routine = SettleErasuresUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            scene.pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        )),
        members: Arc::new(InMemoryMemberDirectory::default()),
        storage: Arc::new(InMemoryStorage::default()),
    };
    routine.handle(Scene::after_contest(now)).await.unwrap();
    assert_eq!(scene.status(failing).await, "open");
    assert_eq!(scene.status(next).await, "applied");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_document_that_is_refused_never_reaches_the_bucket(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let whole = ErasureTarget::Contact;
    let id = scene.open(ana, whole, Some(file()), now).await.unwrap();
    let storage = Arc::new(InMemoryStorage::default());
    let use_case = AnswerErasureUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            scene.pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        )),
        passwords: Arc::new(FakePasswordCheck),
        storage: storage.clone(),
    };
    for (id, status) in [(id, 409), (Uuid::now_v7(), 404)] {
        let reply = ErasureReply::Attach {
            file: b"%PDF-1.4".to_vec(),
            current_password: String::new(),
            ip_subject: String::new(),
        };
        let request = AnswerErasureRequest { id, reply };
        let refused = use_case.handle(ana, request).await.unwrap_err();
        assert_eq!(refused.status().as_u16(), status);
    }
    let use_case = RequestErasureUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            scene.pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        )),
        passwords: Arc::new(FakePasswordCheck),
        storage: storage.clone(),
        members: Arc::new(InMemoryMemberDirectory::default()),
    };
    for (contact_id, status) in [(scene.contact_id, 409), (Uuid::now_v7(), 404)] {
        let request = RequestErasureRequest {
            contact_id,
            target: whole,
            shown: Default::default(),
            reason: "A pessoa pediu por escrito.".into(),
            current_password: PASSWORD.into(),
            ip_subject: String::new(),
            file: Some(b"%PDF-1.4".to_vec()),
        };
        let refused = use_case.handle(ana, request).await.err().unwrap();
        assert_eq!(refused.status().as_u16(), status);
    }
    let everything = Scope::everything_in(ana.workspace_id());
    let mut conn = scene.pool.acquire().await.unwrap();
    let contact = contacts::find(&mut conn, &encryption(), everything, scene.contact_id)
        .await
        .unwrap()
        .unwrap();
    insert_deal(&scene.pool, &[&contact]).await;
    scene
        .run("UPDATE customers.deals SET closed_on = current_date, closing_id = id")
        .await;
    let request = RequestErasureRequest {
        contact_id: scene.contact_id,
        target: whole,
        shown: Default::default(),
        reason: "A pessoa pediu por escrito.".into(),
        current_password: PASSWORD.into(),
        ip_subject: String::new(),
        file: Some(b"%PDF-1.4".to_vec()),
    };
    let kept = use_case.handle(ana, request).await.unwrap().data;
    assert!(matches!(kept, ErasureAttempt::Retained { .. }));
    let stored = storage.list(ana.workspace_id(), "erasure-requests").await;
    assert!(stored.unwrap().is_empty());
}

impl Scene {
    /// An item contested without the document, and the whole customer, both due at the same run.
    async fn item_and_whole(&self, now: OffsetDateTime) -> (Uuid, Uuid, OffsetDateTime) {
        let sent = self.sent_file("contact-documents/a.pdf").await;
        let item = ErasureTarget::File(sent);
        let item = self.open(&self.ana, item, None, now).await.unwrap();
        self.answer(&self.bia, item, contest(), now).await.unwrap();
        let terms = ErasureTerms::starting(now, false).contested(now);
        let same_day = (0..30)
            .map(|days| now + Duration::days(days))
            .find(|day| {
                Some(ErasureTerms::starting(*day, false).contest_until) == terms.attach_until
            })
            .unwrap();
        let whole = ErasureTarget::Contact;
        let whole = self.open(&self.ana, whole, None, same_day).await.unwrap();
        (item, whole, Self::after_contest(same_day))
    }

    async fn run_routine(&self, now: OffsetDateTime) {
        let routine = SettleErasuresUseCase {
            requests: Arc::new(PostgresErasureRequestRepository::new(
                self.pool.clone(),
                encryption(),
                crate::test_support::no_properties(),
            )),
            members: Arc::new(InMemoryMemberDirectory::default()),
            storage: Arc::new(InMemoryStorage::default()),
        };
        routine.handle(now).await.unwrap();
    }

    async fn told_of(&self, kind: &str) -> Vec<Uuid> {
        sqlx::query_scalar(
            "SELECT member_id FROM customers.owner_notices WHERE kind = $1 ORDER BY member_id",
        )
        .bind(kind)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    fn both_sides(&self) -> Vec<Uuid> {
        let mut sides = [&self.ana, &self.bia].map(|side| side.agency_member_id().unwrap());
        sides.sort_unstable();
        sides.to_vec()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_hears_that_it_fell_when_the_same_run_erases_the_customer(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (item, whole, due) = scene.item_and_whole(clock::now()).await;
    scene.run_routine(due).await;

    assert_eq!(scene.status(whole).await, "applied");
    assert_eq!(scene.status(item).await, "cancelled");
    assert_eq!(scene.told_of("erasure_fallen").await, Vec::<Uuid>::new());
    assert_eq!(scene.told_of("erasure_applied").await, scene.both_sides());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_holds_when_the_customer_was_asked_first_and_the_routine_is_late(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let whole = ErasureTarget::Contact;
    let whole = scene.open(ana, whole, None, now).await.unwrap();
    let sent = scene.sent_file("contact-documents/a.pdf").await;
    let later = now + Duration::DAY;
    let item = ErasureTarget::File(sent);
    let item = scene.open(ana, item, None, later).await.unwrap();
    let contested = scene.answer(&scene.bia, item, contest(), later).await;
    contested.unwrap();
    scene.run_routine(now + Duration::days(40)).await;

    assert_eq!(scene.status(whole).await, "applied");
    assert_eq!(scene.status(item).await, "cancelled");
    assert_eq!(scene.told_of("erasure_fallen").await, Vec::<Uuid>::new());
    assert_eq!(scene.told_of("erasure_applied").await, scene.both_sides());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_item_falls_when_a_closed_deal_holds_the_customer(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (item, whole, due) = scene.item_and_whole(clock::now()).await;
    let mut conn = scene.pool.acquire().await.unwrap();
    let scope: Scope = (&scene.ana).into();
    let contact = contacts::find(&mut conn, &encryption(), scope, scene.contact_id)
        .await
        .unwrap()
        .unwrap();
    insert_deal(&scene.pool, &[&contact]).await;
    scene
        .run("UPDATE customers.deals SET closing_id = id, closed_on = current_date")
        .await;
    scene.run_routine(due).await;

    assert_eq!(scene.status(whole).await, "open");
    assert_eq!(scene.status(item).await, "fallen");
    assert_eq!(scene.told_of("erasure_fallen").await, scene.both_sides());
    assert_eq!(scene.told_of("erasure_applied").await, Vec::<Uuid>::new());
    assert_eq!(scene.count(ERASED).await, 0);
}

impl Scene {
    async fn remove_and_restore(&self) -> Result<(), String> {
        self.run("UPDATE customers.contacts SET deleted_at = now()")
            .await;
        self.restore().await
    }

    async fn restore(&self) -> Result<(), String> {
        let privacy = PostgresPrivacyRepository::new(
            self.pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        );
        let audit = contact_restored(&self.ana, self.contact_id).unwrap();
        let restored = privacy.restore((&self.ana).into(), self.contact_id, clock::now(), audit);
        restored.await.map_err(told)
    }

    /// Contested, and the written request never came.
    async fn fall(&self, target: ErasureTarget, now: OffsetDateTime) {
        let id = self.open(&self.ana, target, None, now).await.unwrap();
        self.answer(&self.bia, id, contest(), now).await.unwrap();
        let until = ErasureTerms::starting(now, false).contested(now);
        let days = until.attach_until.unwrap() - clock::business_date(now);
        let settled = self.settle(id, now + days + Duration::DAY).await.unwrap();
        assert_eq!(settled.status, ErasureStatus::Fallen);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancelled_request_does_not_keep_the_customer_removed(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let whole = ErasureTarget::Contact;
    let id = scene.open(ana, whole, None, now).await.unwrap();
    assert_eq!(
        scene.remove_and_restore().await.unwrap_err(),
        "Há um pedido aberto para apagar dados deste cliente. Espere o fim dele."
    );
    scene
        .answer(ana, id, ErasureAnswer::Cancel, now)
        .await
        .unwrap();
    assert_eq!(scene.restore().await, Ok(()));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_for_the_whole_customer_that_ended_without_the_document_keeps_them_removed(
    pool: PgPool,
) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let whole = ErasureTarget::Contact;
    scene.fall(whole, now).await;
    let refused = Err("Houve um pedido para apagar todos os dados deste cliente, encerrado sem o documento da pessoa. \
                       Não dá para restaurar."
        .to_string());
    assert_eq!(scene.remove_and_restore().await, refused);

    let id = scene.open(ana, whole, Some(file()), now).await.unwrap();
    scene
        .answer(ana, id, ErasureAnswer::Cancel, now)
        .await
        .unwrap();
    assert_eq!(scene.restore().await, refused, "another one was cancelled");
    let live = "SELECT count(*) FROM customers.contacts WHERE deleted_at IS NULL";
    assert_eq!(scene.count(live).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_for_one_item_that_ended_without_the_document_does_not_keep_them_removed(
    pool: PgPool,
) {
    let scene = scene(pool, Ownership::Broker).await;
    let rg = ErasureTarget::Block(DataBlock::Rg);
    scene.fall(rg, clock::now()).await;
    assert_eq!(scene.remove_and_restore().await, Ok(()));
}

#[sqlx::test(migrations = "./migrations")]
async fn what_a_request_erased_of_the_customer_stays_erased_after_a_restoration(pool: PgPool) {
    let scene = scene(pool, Ownership::Broker).await;
    let (ana, now) = (&scene.ana, clock::now());
    let sent = scene.sent_file("contact-documents/a.pdf").await;
    let erase = async |target| {
        let id = scene.open(ana, target, None, now).await.unwrap();
        let settled = scene.settle(id, Scene::after_contest(now)).await.unwrap();
        assert_eq!(settled.status, ErasureStatus::Applied);
    };
    erase(ErasureTarget::Block(DataBlock::Document)).await;
    erase(ErasureTarget::File(sent)).await;
    scene
        .run("UPDATE customers.contacts SET deleted_at = now()")
        .await;
    // Asked when the customer was already out of the lists.
    erase(ErasureTarget::Block(DataBlock::Rg)).await;
    assert_eq!(scene.restore().await, Ok(()));

    let row: (bool, bool, bool, bool) = sqlx::query_as(
        "SELECT deleted_at IS NULL, document IS NULL AND document_type IS NULL, \
         rg IS NULL AND rg_issuer IS NULL, profession IS NOT NULL FROM customers.contacts",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(row, (true, true, true, true));
    let kept = "SELECT (SELECT count(*) FROM customers.contact_documents WHERE deleted_at IS NULL OR file_name <> '') \
         + (SELECT count(*) FROM customers.contact_data_facts WHERE block IN ('document', 'rg'))";
    assert_eq!(scene.count(kept).await, 0);
}
