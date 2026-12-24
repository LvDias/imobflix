use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, SignedInUser, UseCaseError};

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::TermsAcceptance;

pub struct ListAcceptedTermsRequest {
    pub page: PageRequest,
}

pub struct ListAcceptedTermsResponse {
    pub data: Vec<TermsAcceptance>,
    pub meta: PageMeta,
}

pub struct ListAcceptedTermsUseCase {
    pub terms_repository: Arc<dyn TermsRepository>,
}

impl ListAcceptedTermsUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: ListAcceptedTermsRequest,
    ) -> Result<ListAcceptedTermsResponse, UseCaseError> {
        let (data, total) = self
            .terms_repository
            .list(user.user_id, request.page)
            .await?;
        Ok(ListAcceptedTermsResponse {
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
    use crate::application::repositories::fakes::InMemoryTermsRepository;

    #[tokio::test]
    async fn a_person_lists_only_what_they_accepted() {
        let terms_repository = Arc::new(InMemoryTermsRepository::default());
        let person = || SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let [ana, bia] = [person(), person()];
        terms_repository
            .record(ana.user_id, "1.0", clock::now())
            .await
            .unwrap();
        let use_case = ListAcceptedTermsUseCase { terms_repository };

        for (user, expected) in [(ana, 1), (bia, 0)] {
            let page = PageRequest::default();
            let request = ListAcceptedTermsRequest { page };
            let listed = use_case.handle(user, request).await.unwrap();
            assert_eq!(listed.data.len(), expected);
            assert_eq!(listed.meta.total, expected as u64);
        }
    }
}
