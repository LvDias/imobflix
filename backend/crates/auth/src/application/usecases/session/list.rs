use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::SessionRepository;
use crate::enterprise::entities::Session;

pub struct ListSessionsRequest {
    pub page: PageRequest,
}

pub struct ListSessionsResponse {
    pub data: Vec<Session>,
    pub meta: PageMeta,
}

pub struct ListSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl ListSessionsUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: ListSessionsRequest,
    ) -> Result<ListSessionsResponse, UseCaseError> {
        let (data, total) = self
            .session_repository
            .list_active(user.user_id, user.session_id, request.page, clock::now())
            .await?;
        Ok(ListSessionsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::test_support::person_event;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySessionRepository;
    use crate::enterprise::value_objects::Device;

    #[tokio::test]
    async fn lists_only_live_sessions_of_the_user() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let now = clock::now();
        let user_id = Uuid::now_v7();
        let live = Session::new(user_id, Device::default(), now);
        let idle = Session::new(user_id, Device::default(), Session::idle_cutoff(now));
        let other = Session::new(Uuid::now_v7(), Device::default(), now);
        for session in [&live, &idle, &other] {
            let hash = session.id().to_string();
            sessions
                .start(session, &hash, "", &person_event(session.user_id()))
                .await
                .unwrap();
        }
        let user = SignedInUser {
            user_id,
            session_id: live.id(),
        };

        let response = ListSessionsUseCase::new(sessions)
            .handle(
                &user,
                ListSessionsRequest {
                    page: PageRequest::default(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, [live]);
        assert_eq!(response.meta.total, 1);
    }
}
