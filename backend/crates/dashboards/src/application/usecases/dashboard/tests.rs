use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::forget::ForgetDashboardsUseCase;
use super::get::{GetDashboardRequest, GetDashboardUseCase};
use super::list::ListDashboardsUseCase;
use super::register::{RegisterDashboardRequest, RegisterDashboardUseCase};
use super::remove::{RemoveDashboardRequest, RemoveDashboardUseCase};
use super::update::{UpdateDashboardRequest, UpdateDashboardUseCase};
use crate::application::members::{FixedMember, FixedMembers};
use crate::application::repositories::fakes::InMemoryDashboardRepository;
use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::{Dashboard, Owner};

struct Scene {
    members: Arc<FixedMembers>,
    repository: Arc<InMemoryDashboardRepository>,
    ana: Actor,
    bia: Actor,
}

fn actor(user_id: Uuid, workspace_id: Uuid, channel: Channel) -> Actor {
    Actor::new(user_id, workspace_id, Vec::new(), channel)
}

fn scene() -> Scene {
    let [account, ana, bia] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
    let member = |user_id| FixedMember {
        id: Uuid::now_v7(),
        workspace_id: account,
        user_id,
        ended_at: None,
    };
    Scene {
        members: Arc::new(FixedMembers(vec![member(ana), member(bia)])),
        repository: Arc::default(),
        ana: actor(ana, account, Channel::Web),
        bia: actor(bia, account, Channel::Web),
    }
}

impl Scene {
    async fn register(&self, who: &Actor, name: &str) -> Result<Dashboard, UseCaseError> {
        let request = RegisterDashboardRequest {
            name: name.into(),
            cards: Vec::new(),
        };
        RegisterDashboardUseCase::new(self.members.clone(), self.repository.clone())
            .handle(who, request)
            .await
    }

    async fn update(&self, who: &Actor, id: Uuid, version: i32) -> Result<Dashboard, UseCaseError> {
        let request = UpdateDashboardRequest {
            id,
            version,
            name: "Outro".into(),
            cards: Vec::new(),
        };
        UpdateDashboardUseCase::new(self.members.clone(), self.repository.clone())
            .handle(who, request)
            .await
    }

    async fn remove(&self, who: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        RemoveDashboardUseCase::new(self.members.clone(), self.repository.clone())
            .handle(who, RemoveDashboardRequest { id })
            .await
    }

    async fn get(&self, who: &Actor, id: Uuid) -> Result<Dashboard, UseCaseError> {
        GetDashboardUseCase::new(self.members.clone(), self.repository.clone())
            .handle(who, GetDashboardRequest { id })
            .await
    }

    async fn list(&self, who: &Actor) -> Result<Vec<Dashboard>, UseCaseError> {
        ListDashboardsUseCase::new(self.members.clone(), self.repository.clone())
            .handle(who)
            .await
    }
}

#[tokio::test]
async fn a_dashboard_is_only_of_who_made_it() {
    let scene = scene();
    let made = scene.register(&scene.ana, "Meu").await.unwrap();
    assert_eq!(scene.get(&scene.ana, made.id).await.unwrap(), made);
    assert_eq!(
        scene.list(&scene.ana).await.unwrap(),
        std::slice::from_ref(&made)
    );
    assert_eq!(scene.list(&scene.bia).await.unwrap(), []);
    for id in [made.id, Uuid::now_v7()] {
        let missing = [
            scene.get(&scene.bia, id).await.unwrap_err(),
            scene.update(&scene.bia, id, 1).await.unwrap_err(),
            scene.remove(&scene.bia, id).await.unwrap_err(),
        ];
        assert!(
            missing
                .iter()
                .all(|error| matches!(error, UseCaseError::NotFound(_)))
        );
    }
    let nobody = actor(Uuid::now_v7(), scene.ana.workspace_id(), Channel::Web);
    let refused = scene.list(&nobody).await;
    assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    scene.remove(&scene.ana, made.id).await.unwrap();
    assert_eq!(scene.list(&scene.ana).await.unwrap(), []);
}

#[tokio::test]
async fn an_old_page_changes_nothing() {
    let scene = scene();
    let made = scene.register(&scene.ana, "Meu").await.unwrap();
    let changed = scene.update(&scene.ana, made.id, 1).await.unwrap();
    assert_eq!((changed.name.as_str(), changed.version), ("Outro", 2));
    let late = scene.update(&scene.ana, made.id, 1).await;
    assert!(matches!(late, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.get(&scene.ana, made.id).await.unwrap(), changed);
}

#[tokio::test]
async fn a_person_has_ten_dashboards_in_an_account() {
    let scene = scene();
    for _ in 0..10 {
        scene.register(&scene.ana, "Meu").await.unwrap();
    }
    let refused = scene.register(&scene.ana, "Meu").await;
    let Err(UseCaseError::LimitReached { code, .. }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(code, "dashboard_limit");
    scene.register(&scene.bia, "Meu").await.unwrap();
}

#[tokio::test]
async fn the_chat_changes_nothing() {
    let scene = scene();
    let made = scene.register(&scene.ana, "Meu").await.unwrap();
    let chat = actor(
        scene.ana.user_id(),
        scene.ana.workspace_id(),
        Channel::Assistant,
    );
    let refused = [
        scene.register(&chat, "Meu").await.map(drop),
        scene.update(&chat, made.id, 1).await.map(drop),
        scene.remove(&chat, made.id).await,
    ];
    assert!(
        refused
            .iter()
            .all(|answer| matches!(answer, Err(UseCaseError::Forbidden)))
    );
}

#[tokio::test]
async fn a_dashboard_outlives_its_membership_for_sixty_days() {
    let now = clock::now();
    let repository = Arc::new(InMemoryDashboardRepository::default());
    let ends = [
        None,
        Some(now - Duration::days(59)),
        Some(now - Duration::days(61)),
    ];
    let members: Vec<_> = ends
        .map(|ended_at| FixedMember {
            id: Uuid::now_v7(),
            workspace_id: Uuid::nil(),
            user_id: Uuid::now_v7(),
            ended_at,
        })
        .to_vec();
    for member in &members {
        let owner = Owner {
            workspace_id: member.workspace_id,
            member_id: member.id,
        };
        let dashboard = Dashboard::new(owner, "Meu", Vec::new(), now).unwrap();
        repository.insert(&dashboard, 10).await.unwrap();
    }
    let kept = vec![members[0].id, members[1].id];
    let forget = ForgetDashboardsUseCase::new(Arc::new(FixedMembers(members)), repository.clone());
    assert_eq!(forget.handle(now).await.unwrap(), 1);
    assert_eq!(repository.members().await.unwrap(), kept);
}
