use std::sync::Arc;

use async_trait::async_trait;
use auth::AuthContext;
use properties::{Member, MemberDirectory, PhotoSpace, PropertiesContext};
use shared_kernel::{Storage, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

pub struct AuthPropertyMembers(pub AuthContext);

pub fn properties_context(
    pool: PgPool,
    auth: &AuthContext,
    storage: Arc<dyn Storage>,
    photo_space: PhotoSpace,
) -> PropertiesContext {
    PropertiesContext {
        pool,
        members: Arc::new(AuthPropertyMembers(auth.clone())),
        storage,
        photo_space,
    }
}

#[async_trait]
impl MemberDirectory for AuthPropertyMembers {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        let members = self.0.members_with(workspace_id, "member:read").await?;
        let members = members.into_iter().map(|member| Member {
            id: member.id,
            user_id: member.user_id,
            name: member.name,
        });
        Ok(members.collect())
    }
}
