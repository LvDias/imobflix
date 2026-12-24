use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{authorize, require_web};
use crate::application::audit::{contact_merged, deal_event};
use crate::application::repositories::traits::{ContactMerge, MergeResult, PrivacyRepository};
use crate::enterprise::entities::{Contact, Deal};

pub struct MergeContactsRequest {
    pub id: Uuid,
    pub version: i64,
    pub other_id: Uuid,
    pub other_version: i64,
}

pub enum MergeAttempt {
    Merged(Box<Contact>),
    OppositeSides {
        deal_id: Uuid,
        property_title: Option<String>,
    },
}

pub struct MergeContactsResponse {
    pub data: MergeAttempt,
}

pub struct MergeContactsUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl MergeContactsUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MergeContactsRequest,
    ) -> Result<MergeContactsResponse, UseCaseError> {
        authorize_merge(actor)?;
        let [before, removed] =
            find_pair(self.privacy_repository.as_ref(), actor, &request).await?;
        let after = before.merged_with(&removed)?;
        let audit = |new_assignee| contact_merged(actor, &before, &after, &removed, new_assignee);
        let deal_audit = |before: &Deal, after: &Deal| {
            deal_event(actor, AuditAction::Updated, Some(before), after)
        };
        let merge = ContactMerge {
            scope: actor.into(),
            before: &before,
            after: &after,
            removed: &removed,
            author_id: actor.user_id(),
            audit: &audit,
            deal_audit: &deal_audit,
        };
        let data = match self.privacy_repository.merge(merge).await? {
            MergeResult::Merged => MergeAttempt::Merged(Box::new(after)),
            MergeResult::OppositeSides {
                deal_id,
                property_title,
            } => MergeAttempt::OppositeSides {
                deal_id,
                property_title,
            },
        };

        Ok(MergeContactsResponse { data })
    }
}

pub(super) async fn find_pair(
    privacy_repository: &dyn PrivacyRepository,
    actor: &Actor,
    request: &MergeContactsRequest,
) -> Result<[Contact; 2], UseCaseError> {
    if request.id == request.other_id {
        return Err(UseCaseError::validation(
            "other_id",
            "Escolha outro cadastro para unir.",
        ));
    }
    let one = find(privacy_repository, actor, request.id, request.version).await?;
    let other = find(
        privacy_repository,
        actor,
        request.other_id,
        request.other_version,
    )
    .await?;
    privacy_repository
        .refuse_other_origins(actor.into(), [&one, &other])
        .await?;
    Ok([one, other])
}

async fn find(
    privacy_repository: &dyn PrivacyRepository,
    actor: &Actor,
    id: Uuid,
    version: i64,
) -> Result<Contact, UseCaseError> {
    let contact = privacy_repository
        .find(actor.into(), id)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
    if contact.version() != version {
        return Err(UseCaseError::Conflict("contact".into()));
    }
    Ok(contact)
}

pub(super) fn authorize_merge(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.agency_member_id().is_none() {
        return authorize(actor);
    }
    actor.require("customer:write")?;
    actor.require("customer:document")?;
    require_web(actor)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{Channel, clock};

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::ContactData;
    use crate::enterprise::value_objects::WhatsApp;
    use crate::test_support::{actor, full_contact_data};

    fn pair(workspace_id: Uuid) -> [Contact; 2] {
        let now = clock::now();
        let whatsapp = WhatsApp::parse("62900000002").unwrap();
        let bare = ContactData::named("Ana I.".into(), whatsapp, now);
        [bare, full_contact_data()].map(|data| Contact::new(workspace_id, data, now).unwrap())
    }

    fn request(kept: &Contact, removed: &Contact) -> MergeContactsRequest {
        MergeContactsRequest {
            id: kept.id(),
            version: kept.version(),
            other_id: removed.id(),
            other_version: removed.version(),
        }
    }

    #[tokio::test]
    async fn the_kept_one_is_filled_and_the_audit_names_both_without_their_data() {
        let workspace_id = Uuid::now_v7();
        let [kept, removed] = pair(workspace_id);
        let repository = InMemoryPrivacyRepository::default()
            .with(&kept)
            .with(&removed);
        let repository = Arc::new(repository);
        let manager = actor(workspace_id, &["customer:manage"]);

        let merged = MergeContactsUseCase::new(repository.clone())
            .handle(&manager, request(&kept, &removed))
            .await
            .unwrap();

        assert!(matches!(merged.data, MergeAttempt::Merged(contact) if contact.version() == 2));
        let [saved] = repository.contacts().try_into().unwrap();
        assert_eq!(saved.data().name, "Ana I.");
        assert!(saved.data().document == removed.data().document);
        let [updated, deleted] = repository.events().try_into().unwrap();
        let changes = &updated.payload["changes"];
        assert_eq!(updated.payload["action"], "updated");
        assert_eq!(changes["merged_contact_id"], json!(removed.id()));
        assert_eq!(deleted.payload["action"], "deleted");
        assert_eq!(deleted.payload["entity_id"], json!(removed.id()));
        assert_eq!(
            deleted.payload["changes"],
            json!({ "merged_into_id": kept.id() })
        );
        for secret in ["52998224725", "ana@example.com", "1234567", "Prefere"] {
            assert!(!changes.to_string().contains(secret), "{secret}");
        }
    }

    #[tokio::test]
    async fn refusals_change_nothing() {
        let workspace_id = Uuid::now_v7();
        let [kept, removed] = pair(workspace_id);
        let repository = InMemoryPrivacyRepository::default()
            .with(&kept)
            .with(&removed);
        let repository = Arc::new(repository);
        let use_case = MergeContactsUseCase::new(repository.clone());
        let manager = actor(workspace_id, &["customer:manage"]);
        let writer = actor(workspace_id, &["customer:write", "customer:document"]);
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        let machine = Actor::new(
            Uuid::now_v7(),
            workspace_id,
            vec!["customer:manage".into()],
            Channel::Mcp,
        );
        let stale = MergeContactsRequest {
            other_version: 9,
            ..request(&kept, &removed)
        };
        for (who, request, status) in [
            (&writer, request(&kept, &removed), 403),
            (&machine, request(&kept, &removed), 403),
            (&stranger, request(&kept, &removed), 404),
            (&manager, request(&kept, &kept), 422),
            (&manager, stale, 409),
        ] {
            let refused = use_case.handle(who, request).await.err().unwrap();
            assert_eq!(refused.status(), status);
        }
        assert_eq!(repository.contacts().len(), 2);
        assert_eq!(repository.events(), []);
    }

    #[tokio::test]
    async fn both_sides_of_one_deal_come_back_with_the_deal() {
        let workspace_id = Uuid::now_v7();
        let [kept, removed] = pair(workspace_id);
        let deal = Uuid::now_v7();
        let mut repository = InMemoryPrivacyRepository::default();
        repository.refuses_merge = Some(MergeResult::OppositeSides {
            deal_id: deal,
            property_title: None,
        });
        let repository = Arc::new(repository.with(&kept).with(&removed));

        let refused = MergeContactsUseCase::new(repository)
            .handle(
                &actor(workspace_id, &["customer:manage"]),
                request(&kept, &removed),
            )
            .await
            .unwrap();

        assert!(
            matches!(refused.data, MergeAttempt::OppositeSides { deal_id, .. } if deal_id == deal)
        );
    }
}
