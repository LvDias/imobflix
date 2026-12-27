//! What goes of who referred a customer (criterion 18 of docs/product/referral-and-reviews.md).
use super::*;
use crate::tests::property_owners::anonymize;

const NAME: &str = "Cliente Inventada";
const NOTE: &str = "Vizinha dela";
/// In the individual accounts: who was referred, who referred, the note and why it is not valid.
const THERE: &str = "SELECT string_agg(concat_ws(' < ', d.name, r.name, i.note, i.invalid_reason), ', ' ORDER BY d.name) \
     FROM customers.referrals i JOIN auth.workspaces w ON w.id = i.workspace_id AND w.kind = 'individual' \
     JOIN customers.contacts d ON d.id = i.contact_id JOIN customers.contacts r ON r.id = i.referrer_id";
const ON_THE_WAY: &str = "SELECT count(*)::text FROM customers.departure_referrals";
const ARRIVED: &str = "SELECT count(*)::text FROM customers.arrivals";

impl Asked {
    /// Nobody left yet. Returns the session of Bia, who will.
    async fn before_leaving(pool: PgPool) -> (Self, String) {
        let app = app_role_pool(&pool).await;
        let router = router(app.clone());
        let (_, people) = agency(&pool).await;
        let of_ana = people[0].sign_in(&router).await;
        let of_bia = people[1].sign_in(&router).await;
        let emails = Arc::new(InMemoryEmailGateway::default());
        let auth = auth_context(app.clone(), emails.clone(), Arc::default());
        let asked = Self {
            context: customers_context(&app, &auth),
            pool,
            app,
            router,
            emails,
            of_ana,
            people,
        };
        (asked, of_bia)
    }

    async fn refer(&self, session: &str, referred: Uuid, body: Value) {
        let uri = format!("/api/contacts/{referred}/referral");
        let (status, answer) = call(&self.router, session, "PUT", &uri, body).await;
        assert_eq!(status, 204, "{answer}");
    }

    async fn is_not_valid(&self, session: &str, referred: Uuid, reason: &str) {
        let uri = format!("/api/contacts/{referred}/referral/validity");
        let body = json!({ "version": 1, "is_valid": false, "reason": reason });
        let (status, answer) = call(&self.router, session, "PUT", &uri, body).await;
        assert_eq!(status, 204, "{answer}");
    }

    async fn hold(&self, session: &str, contact: Uuid) {
        let sale = closing_questions::sale_of(&self.router, session, contact).await;
        let proposal = json!({
            "deal_id": sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
        });
        create(&self.router, session, "/api/activities", proposal).await;
    }

    async fn end_holds(&self) {
        self.run(
            "UPDATE customers.departure_deals \
             SET held_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date - 1",
        )
        .await;
        let holds = customers::departure_holds(&self.context);
        holds.handle(clock::now()).await.unwrap();
    }

    /// Bia leaves the agency, and what does not wait for a deal is copied.
    async fn bia_leaves(&self, session: &str) {
        let bia = &self.people[1];
        let mine = preview(&self.router, session, "").await;
        let member_id = member_of(&self.pool, bia).await;
        let workspace_id = bia.workspace_id;
        leave(&self.app, workspace_id, bia, member_id, version(&mine))
            .await
            .unwrap();
        self.copy().await;
        self.open_account(bia).await;
    }

    /// In the individual account.
    async fn arrived_as(&self, name: &str) -> Uuid {
        sqlx::query_scalar(
            "SELECT c.id FROM customers.contacts c JOIN customers.arrivals a ON a.contact_id = c.id WHERE c.name = $1",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn by(referrer: Uuid) -> Value {
    json!({ "referrer_id": referrer, "note": NOTE })
}

#[sqlx::test(migrations = false)]
async fn only_what_nobody_but_the_broker_wrote_goes_and_nothing_says_that_more_stayed(
    pool: PgPool,
) {
    let (asked, of_bia) = Asked::before_leaving(pool).await;
    let of_ana = &asked.of_ana;
    let mine = async |name: &str| register(&asked.router, &of_bia, name, Some("me")).await;
    let rosa = mine("Rosa").await;
    let [davi, recorded, noted, marked, stays] = [
        mine("Davi").await,
        mine("Registrada pela Ana").await,
        mine("Anotada pela Ana").await,
        mine("Marcada pela Ana").await,
        mine("Indicada por quem fica").await,
    ];
    let mora = register(&asked.router, of_ana, "Mora", Some("agency")).await;
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = $2 WHERE id = $1")
        .bind(mora)
        .bind(member_of(&asked.pool, &asked.people[1]).await)
        .execute(&asked.pool)
        .await
        .unwrap();

    asked.refer(&of_bia, davi, by(rosa)).await;
    asked.is_not_valid(&of_bia, davi, "Já era cliente").await;
    let of_the_owner = json!({ "referrer_id": rosa, "note": "Escrito pela titular" });
    asked.refer(of_ana, recorded, of_the_owner).await;
    asked.refer(&of_bia, noted, by(rosa)).await;
    let changed = json!({ "referrer_id": rosa, "note": "Escrito pela titular", "version": 1 });
    asked.refer(of_ana, noted, changed).await;
    let again = json!({ "referrer_id": rosa, "note": NOTE, "version": 2 });
    asked.refer(&of_bia, noted, again).await;
    asked.refer(&of_bia, marked, by(rosa)).await;
    let reason = "Escrito pela titular";
    asked.is_not_valid(of_ana, marked, reason).await;
    asked.refer(&of_bia, stays, by(mora)).await;
    asked.refer(of_ana, mora, by(rosa)).await;
    asked
        .run("UPDATE customers.referrals SET recorded_at = '2026-03-04 12:00Z'")
        .await;

    asked.bia_leaves(&of_bia).await;
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "1");
    let readable = "SELECT count(*)::text FROM customers.departure_referrals \
         WHERE position(convert_to('Vizinha', 'UTF8') IN content) > 0 \
         OR position(convert_to('cliente', 'UTF8') IN content) > 0";
    assert_eq!(text(&asked.pool, readable).await, "0");
    asked.arrive().await;
    asked.arrive().await;
    assert_eq!(text(&asked.pool, ARRIVED).await, "6");
    let whole = "Davi < Rosa < Vizinha dela < Já era cliente";
    assert_eq!(text(&asked.pool, THERE).await, whole);
    let kept = "SELECT concat_ws(' ', i.recorded_at = '2026-03-04 12:00Z', i.invalidated_at IS NOT NULL, \
         i.recorded_by_user_id = d.user_id, i.has_other_author) FROM customers.referrals i \
         JOIN auth.workspaces w ON w.id = i.workspace_id AND w.kind = 'individual', customers.departures d";
    assert_eq!(text(&asked.pool, kept).await, "t t t f");
    let in_the_agency = "SELECT count(*)::text FROM customers.referrals i \
         JOIN auth.workspaces w ON w.id = i.workspace_id AND w.kind = 'agency'";
    assert_eq!(text(&asked.pool, in_the_agency).await, "6");

    let events = "SELECT string_agg(payload::text, ' ') FROM kernel.outbox \
         WHERE payload::text LIKE '%\"recorded\"%' AND payload::text LIKE '%\"system\"%'";
    let events = text(&asked.pool, events).await;
    assert_eq!(events.matches("\"recorded\"").count(), 1, "{events}");
    let agency_id = asked.people[1].workspace_id.to_string();
    for private in [agency_id.as_str(), "Rosa", "Davi"] {
        assert!(!events.contains(private), "{events}");
    }
    let typed = "SELECT count(*)::text FROM kernel.outbox \
         WHERE payload::text ~ 'Vizinha dela|Já era cliente|Escrito pela titular'";
    assert_eq!(text(&asked.pool, typed).await, "0");

    // A restore of a backup from before Davi arrived: the copy is made again, and finds Rosa there.
    for sql in [
        "DELETE FROM customers.arrivals WHERE package_id = (SELECT id FROM customers.departure_packages WHERE contact_id = $1)",
        "DELETE FROM customers.departure_packages WHERE contact_id = $1",
    ] {
        let done = sqlx::query(sql).bind(davi).execute(&asked.pool).await;
        assert_eq!(done.unwrap().rows_affected(), 1);
    }
    asked.copy().await;
    asked.arrive().await;
    let twice = format!("{whole}, {whole}");
    assert_eq!(text(&asked.pool, THERE).await, twice);
    asked.originals(31).await;
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "0");
}

/// The first one arrives and leaves the agency by the term long before the other one is let go.
#[sqlx::test(migrations = false)]
async fn whoever_of_the_two_arrives_last_brings_it(pool: PgPool) {
    let (asked, of_bia) = Asked::before_leaving(pool).await;
    let mine = async |name: &str| register(&asked.router, &of_bia, name, Some("me")).await;
    let [davi, rosa] = [mine("Davi").await, mine("Rosa").await];
    let [lia, nina] = [mine("Lia").await, mine("Nina").await];
    asked.refer(&of_bia, davi, by(rosa)).await;
    asked.refer(&of_bia, lia, by(nina)).await;
    for held in [davi, nina] {
        asked.hold(&of_bia, held).await;
    }
    asked.bia_leaves(&of_bia).await;
    // What is written in the agency after the departure stays there.
    let later = "UPDATE customers.referrals SET note = 'Escrito depois', version = version + 1, \
         has_other_author = true";
    asked.run(later).await;
    asked.arrive().await;
    assert_eq!(text(&asked.pool, ARRIVED).await, "2");
    assert_eq!(text(&asked.pool, THERE).await, "");
    asked.originals(31).await;
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "2");

    asked.end_holds().await;
    asked.copy().await;
    tokio::join!(asked.arrive(), asked.arrive());
    assert_eq!(text(&asked.pool, ARRIVED).await, "4");
    let both = "Davi < Rosa < Vizinha dela, Lia < Nina < Vizinha dela";
    assert_eq!(text(&asked.pool, THERE).await, both);
}

#[sqlx::test(migrations = false)]
async fn what_happened_there_to_the_first_one_counts(pool: PgPool) {
    let (asked, of_bia) = Asked::before_leaving(pool).await;
    let mine = async |name: &str| register(&asked.router, &of_bia, name, Some("me")).await;
    for (held, first) in [("Davi", "Rosa"), ("Caio", "Nilo"), ("Ivo", "Mara")] {
        let [held, first] = [mine(held).await, mine(first).await];
        asked.refer(&of_bia, held, by(first)).await;
        asked.hold(&of_bia, held).await;
    }
    let [lia, nina] = [mine("Lia").await, mine("Nina").await];
    asked.refer(&of_bia, lia, by(nina)).await;
    asked.hold(&of_bia, nina).await;
    asked.bia_leaves(&of_bia).await;
    asked.arrive().await;
    assert_eq!(text(&asked.pool, ARRIVED).await, "4");
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "4");

    let session = asked.people[1].sign_in(&asked.router).await;
    let viva = register(&asked.router, &session, "Viva", None).await;
    let rosa = asked.arrived_as("Rosa").await.to_string();
    let status = anonymize(&asked.router, &session, &rosa, "Rosa").await;
    assert_eq!(status, 204);
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "3");
    let nilo = format!("/api/contacts/{}", asked.arrived_as("Nilo").await);
    let (status, answer) = call(&asked.router, &session, "DELETE", &nilo, Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    let merged =
        "UPDATE customers.contacts SET merged_into_id = $2, deleted_at = now() WHERE id = $1";
    let merged = sqlx::query(merged).bind(asked.arrived_as("Mara").await);
    merged.bind(viva).execute(&asked.pool).await.unwrap();
    let another = json!({ "referrer_id": viva, "note": "Outra" });
    let lia = asked.arrived_as("Lia").await;
    asked.refer(&session, lia, another).await;

    asked.end_holds().await;
    asked.copy().await;
    asked.arrive().await;
    assert_eq!(text(&asked.pool, ARRIVED).await, "8");
    let left = "Ivo < Viva < Vizinha dela, Lia < Viva < Outra";
    assert_eq!(text(&asked.pool, THERE).await, left);
}

/// Two customers found by the numbers of `CPFS`, the first one referred by the second. Both wait.
async fn two_who_wait(pool: PgPool) -> (Asked, [Uuid; 2]) {
    let (asked, of_bia) = Asked::before_leaving(pool).await;
    let mut both = Vec::new();
    for number in CPFS {
        let contact = register(&asked.router, &of_bia, NAME, Some("me")).await;
        let uri = format!("/api/contacts/{contact}");
        let change = json!({ "document": { "type": "cpf", "value": number } });
        let change = with_version(&asked.router, &of_bia, &uri, change).await;
        let (status, answer) = call(&asked.router, &of_bia, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
        both.push(contact);
    }
    asked.refer(&of_bia, both[0], by(both[1])).await;
    asked.bia_leaves(&of_bia).await;
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "1");
    (asked, both.try_into().unwrap())
}

#[sqlx::test(migrations = false)]
async fn nothing_waits_when_both_arrive_after_the_agency_erased_its_copies(pool: PgPool) {
    let (asked, _) = two_who_wait(pool).await;
    asked.originals(31).await;
    let erased = "SELECT count(original_erased_at)::text FROM customers.departure_contacts";
    assert_eq!(text(&asked.pool, erased).await, "2");
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "1");
    asked.arrive().await;
    let whole = "Cliente Inventada < Cliente Inventada < Vizinha dela";
    assert_eq!(text(&asked.pool, THERE).await, whole);
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "0");
}

/// A closed deal keeps the copy of who was referred in one, and of who referred in the other.
#[sqlx::test(migrations = false)]
async fn nothing_waits_when_both_arrive_and_the_agency_still_keeps_one_of_them(pool: PgPool) {
    let (asked, of_bia) = Asked::before_leaving(pool).await;
    let mine = async |name: &str| register(&asked.router, &of_bia, name, Some("me")).await;
    let [davi, rosa] = [mine("Davi").await, mine("Rosa").await];
    let [lia, nina] = [mine("Lia").await, mine("Nina").await];
    asked.refer(&of_bia, davi, by(rosa)).await;
    asked.refer(&of_bia, lia, by(nina)).await;
    for kept in [davi, nina] {
        closing_questions::sale_of(&asked.router, &of_bia, kept).await;
    }
    asked.bia_leaves(&of_bia).await;
    let closed = "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), workspace_id, deal_id, 'deal_closed', 1, now(), now(), now() \
         FROM customers.deal_parties";
    asked.run(closed).await;
    asked.originals(31).await;
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "2");
    asked.arrive().await;
    let both = "Davi < Rosa < Vizinha dela, Lia < Nina < Vizinha dela";
    assert_eq!(text(&asked.pool, THERE).await, both);
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "0");
    let kept = "SELECT string_agg(c.name, ' ' ORDER BY c.name) FROM customers.contacts c \
         JOIN customers.departure_contacts l ON l.contact_id = c.id WHERE c.anonymized_at IS NULL";
    assert_eq!(text(&asked.pool, kept).await, "Davi Nina");
}

async fn is_erased_while_they_wait(pool: PgPool, number: &str) {
    let (asked, _) = two_who_wait(pool).await;
    asked.ask_to_erase(number).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(&asked.people[1], done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(text(&asked.pool, ON_THE_WAY).await, "0");
    asked.arrive().await;
    assert_eq!(text(&asked.pool, ARRIVED).await, "1");
    assert_eq!(text(&asked.pool, THERE).await, "");
}

#[sqlx::test(migrations = false)]
async fn nothing_arrives_of_who_was_referred_and_erased_while_waiting(pool: PgPool) {
    is_erased_while_they_wait(pool, CPFS[0]).await;
}

#[sqlx::test(migrations = false)]
async fn nothing_arrives_of_who_referred_and_was_erased_while_waiting(pool: PgPool) {
    is_erased_while_they_wait(pool, CPFS[1]).await;
}

#[sqlx::test(migrations = false)]
async fn going_back_to_a_copy_does_not_bring_the_referral_of_who_was_erased_since(pool: PgPool) {
    let (current, [_, referrer]) = two_who_wait(pool).await;
    let restored = current.backup().await;
    current.arrive().await;
    let whole = "Cliente Inventada < Cliente Inventada < Vizinha dela";
    assert_eq!(text(&current.pool, THERE).await, whole);
    let erased = sqlx::query(
        "UPDATE customers.contacts SET name = 'Cliente removido', deleted_at = now(), anonymized_at = now(), \
         document_type = NULL, document = NULL, whatsapp = '' WHERE id = (SELECT a.contact_id FROM customers.arrivals a \
         JOIN customers.departure_packages p ON p.id = a.package_id WHERE p.contact_id = $1)",
    );
    let erased = erased.bind(referrer).execute(&current.pool).await.unwrap();
    assert_eq!(erased.rows_affected(), 1);

    for _ in 0..2 {
        assert_eq!(restored.checks_who_left(&current).await, ["CHECKED"]);
        assert_eq!(text(&restored.pool, ON_THE_WAY).await, "0");
    }
    restored.arrive().await;
    assert_eq!(text(&restored.pool, ARRIVED).await, "1");
    assert_eq!(text(&restored.pool, THERE).await, "");
    restored.dropped(&current).await;
}
