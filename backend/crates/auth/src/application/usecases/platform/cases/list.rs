use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::platform_case_repository::{
    CheckList, PersonCheck, PlatformCaseRepository,
};

pub struct ListCreciChecksRequest {
    pub list: String,
    pub page: Option<u32>,
}

pub struct ListCreciChecksResponse {
    pub data: Vec<PersonCheck>,
    pub waiting: u64,
    pub due: u64,
    pub meta: PageMeta,
}

pub struct ListCreciChecksUseCase {
    pub repository: Arc<dyn PlatformCaseRepository>,
}

impl ListCreciChecksUseCase {
    pub async fn handle(
        &self,
        team: &SignedInUser,
        request: ListCreciChecksRequest,
    ) -> Result<ListCreciChecksResponse, UseCaseError> {
        let list = match request.list.as_str() {
            "waiting" => CheckList::Waiting,
            "due" => CheckList::Due,
            _ => {
                return Err(UseCaseError::validation(
                    "list",
                    "Escolha uma opção da lista.",
                ));
            }
        };
        let page = PageRequest::new(request.page, None)?;
        let today = clock::business_date(clock::now());
        let found = self.repository.list(list, today, page, team).await?;
        let total = match list {
            CheckList::Waiting => found.waiting,
            CheckList::Due => found.due,
        };
        Ok(ListCreciChecksResponse {
            data: found.checks,
            waiting: found.waiting,
            due: found.due,
            meta: page.meta(total),
        })
    }
}
