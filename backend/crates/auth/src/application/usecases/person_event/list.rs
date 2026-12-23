use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, SignedInUser, UseCaseError};

use crate::application::repositories::traits::PersonEventRepository;
use crate::enterprise::entities::PersonEvent;

pub struct ListPersonEventsRequest {
    pub page: PageRequest,
}

pub struct ListPersonEventsResponse {
    pub data: Vec<PersonEvent>,
    pub meta: PageMeta,
}

pub struct ListPersonEventsUseCase {
    person_event_repository: Arc<dyn PersonEventRepository>,
}

impl ListPersonEventsUseCase {
    pub fn new(person_event_repository: Arc<dyn PersonEventRepository>) -> Self {
        Self {
            person_event_repository,
        }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: ListPersonEventsRequest,
    ) -> Result<ListPersonEventsResponse, UseCaseError> {
        let (data, total) = self
            .person_event_repository
            .list(user.user_id, request.page)
            .await?;
        Ok(ListPersonEventsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPersonEventRepository;
    use crate::enterprise::entities::PersonEventKind;

    #[tokio::test]
    async fn a_person_lists_only_the_own_events() {
        let person = || SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let [ana, bia, nobody] = [person(), person(), person()];
        let event = |who| PersonEvent::by(who, PersonEventKind::PasswordChanged, clock::now());
        let use_case = ListPersonEventsUseCase::new(Arc::new(InMemoryPersonEventRepository {
            events: vec![event(&ana), event(&bia), event(&ana)],
        }));

        for (who, expected) in [(ana, 2), (bia, 1), (nobody, 0)] {
            let page = PageRequest::default();
            let listed = use_case
                .handle(&who, ListPersonEventsRequest { page })
                .await;
            let listed = listed.unwrap();
            assert_eq!(listed.meta.total, expected);
            assert!(listed.data.iter().all(|event| event.user_id == who.user_id));
        }
    }
}
