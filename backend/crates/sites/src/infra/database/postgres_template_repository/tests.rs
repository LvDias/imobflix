use shared_kernel::clock;

use super::*;
use crate::application::audit::{TemplateStep, template_changed};
use crate::application::fakes::owner;
use crate::enterprise::value_objects::{Accent, Look, LookOrigin, Picture, ReadyLook};

async fn ready(pool: &PgPool) -> PostgresTemplateRepository {
    shared_kernel::migrate(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
    PostgresTemplateRepository::new(pool.clone())
}

fn template(workspace_id: Uuid, name: &str) -> Template {
    let mut look = ReadyLook::Districts.look();
    look.opening.picture = Some(Picture::Photo {
        key: Uuid::new_v4(),
    });
    // The database keeps microseconds.
    let now = clock::now().replace_nanosecond(0).unwrap();
    Template::new(workspace_id, name, (look, Accent::Green), now).unwrap()
}

fn event(template: &Template) -> OutboxEvent {
    let step = TemplateStep::Created(template);
    template_changed(&owner(template.workspace_id), step).unwrap()
}

async fn events(pool: &PgPool) -> i64 {
    let count = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox");
    count.fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_template_comes_back_as_it_was_made_and_only_to_its_account(pool: PgPool) {
    let repository = ready(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let first = template(ana, "Meu modelo");
    repository.create(&first, &event(&first)).await.unwrap();
    assert_eq!(
        repository.find(ana, first.id).await.unwrap().as_ref(),
        Some(&first)
    );
    assert_eq!(repository.find(bia, first.id).await.unwrap(), None);
    assert!(repository.list(bia).await.unwrap().is_empty());

    let content = (Look::default(), Accent::Pink);
    let second = first
        .clone()
        .changed("Outro", content, first.updated_at)
        .unwrap();
    let of_bia = Template {
        workspace_id: bia,
        ..second.clone()
    };
    for refused in [
        repository.update(&of_bia, &event(&of_bia)).await,
        repository
            .delete(
                of_bia.workspace_id,
                (of_bia.id, of_bia.version),
                &event(&of_bia),
            )
            .await,
        // Of a version that is not there yet.
        repository
            .delete(
                second.workspace_id,
                (second.id, second.version),
                &event(&second),
            )
            .await,
    ] {
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
    repository.update(&second, &event(&second)).await.unwrap();
    assert_eq!(
        repository.list(ana).await.unwrap(),
        std::slice::from_ref(&second)
    );
    let old = repository.update(&second, &event(&second)).await;
    assert!(matches!(old, Err(UseCaseError::Conflict(_))));
    let stored: Value = sqlx::query_scalar("SELECT look FROM sites.templates")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        stored["from"],
        serde_json::json!({ "own": { "id": first.id, "version": 2 } })
    );
    assert_eq!(stored["accent"], "pink");

    assert_eq!(events(&pool).await, 2);
    repository
        .delete(
            second.workspace_id,
            (second.id, second.version),
            &event(&second),
        )
        .await
        .unwrap();
    assert!(repository.list(ana).await.unwrap().is_empty());
    assert_eq!(events(&pool).await, 3);
}

#[sqlx::test(migrations = false)]
async fn an_account_has_up_to_20_with_names_of_their_own(pool: PgPool) {
    let repository = ready(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let field = |refused: Result<(), UseCaseError>| match refused {
        Err(UseCaseError::Validation { field, .. }) => field,
        other => panic!("{other:?}"),
    };
    let first = template(ana, "Praça");
    repository.create(&first, &event(&first)).await.unwrap();
    let same = template(ana, "pRaça");
    let refused = repository.create(&same, &event(&same)).await;
    assert_eq!(field(refused).as_deref(), Some("name"));
    let of_bia = template(bia, "Praça");
    repository.create(&of_bia, &event(&of_bia)).await.unwrap();

    // Two at once, for the last place.
    for number in 2..20 {
        let one = template(ana, &format!("Modelo {number}"));
        repository.create(&one, &event(&one)).await.unwrap();
    }
    let [one, other] = [template(ana, "Último"), template(ana, "Outro último")];
    let [of_one, of_other] = [event(&one), event(&other)];
    let both = tokio::join!(
        repository.create(&one, &of_one),
        repository.create(&other, &of_other)
    );
    let refused = [both.0, both.1].into_iter().filter_map(Result::err);
    let refused: Vec<_> = refused.collect();
    assert!(
        matches!(refused[..], [UseCaseError::Refused(_)]),
        "{refused:?}"
    );
    let own = repository.list(ana).await.unwrap();
    assert_eq!(own.len(), 20);

    let last = own.iter().find(|one| one.name == "Modelo 2").unwrap();
    let content = (last.look.clone(), last.accent);
    let renamed = last.clone().changed("praça", content, last.updated_at);
    let renamed = renamed.unwrap();
    let refused = repository.update(&renamed, &event(&renamed)).await;
    assert_eq!(field(refused).as_deref(), Some("name"));
}

#[sqlx::test(migrations = false)]
async fn one_that_cannot_be_read_is_not_shown_and_stays_as_it_was(pool: PgPool) {
    let repository = ready(&pool).await;
    let one = template(Uuid::now_v7(), "Do futuro");
    repository.create(&one, &event(&one)).await.unwrap();
    let change =
        "UPDATE sites.templates SET look = jsonb_set(look, '{format}', '2') RETURNING look";
    let future: Value = sqlx::query_scalar(change).fetch_one(&pool).await.unwrap();
    assert!(repository.list(one.workspace_id).await.unwrap().is_empty());
    let found = repository.find(one.workspace_id, one.id).await.unwrap();
    assert_eq!(found, None);
    let stored: Value = sqlx::query_scalar("SELECT look FROM sites.templates")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, future);

    let account = one.workspace_id;
    let told = UnreadableTemplate {
        id: one.id,
        version: 1,
        name: "Do futuro".into(),
    };
    assert_eq!(repository.unreadable(account).await.unwrap(), [told]);
    let other = Uuid::now_v7();
    assert!(repository.unreadable(other).await.unwrap().is_empty());
    assert_eq!(repository.version_of(other, one.id).await.unwrap(), None);
    let version = repository.version_of(account, one.id).await.unwrap();
    assert_eq!(version, Some(1));
    let refused = repository.delete(other, (one.id, 1), &event(&one)).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let deleted = repository.delete(account, (one.id, 1), &event(&one)).await;
    deleted.unwrap();
    assert!(repository.unreadable(account).await.unwrap().is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_look_of_more_than_8_kb_is_refused_by_the_table_too(pool: PgPool) {
    let repository = ready(&pool).await;
    let one = template(Uuid::now_v7(), "Um");
    repository.create(&one, &event(&one)).await.unwrap();
    assert!(matches!(one.look.from, LookOrigin::Own { version: 1, .. }));
    let filled = async |bytes: i32| {
        let sql = "UPDATE sites.templates SET look = look || jsonb_build_object('x', \
             repeat('a', $1 - octet_length((look || '{\"x\": \"\"}')::text)))";
        sqlx::query(sql).bind(bytes).execute(&pool).await
    };
    assert!(filled(8193).await.is_err());
    filled(8192).await.unwrap();
}
