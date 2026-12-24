use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::{TermsAcceptance, TermsSchedule};

pub struct AcceptTermsRequest {
    pub version: String,
    pub accepted: bool,
}

#[derive(Debug)]
pub struct AcceptTermsResponse {
    pub data: TermsAcceptance,
}

pub struct AcceptTermsUseCase {
    pub schedule: TermsSchedule,
    pub terms_repository: Arc<dyn TermsRepository>,
}

impl AcceptTermsUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: AcceptTermsRequest,
    ) -> Result<AcceptTermsResponse, UseCaseError> {
        if self.schedule.latest() != Some(request.version.as_str()) {
            return Err(UseCaseError::Refused(
                "Esta não é a versão atual dos textos. Atualize a página, leia de novo e aceite."
                    .into(),
            ));
        }
        if !request.accepted {
            return Err(UseCaseError::validation(
                "accepted",
                "Marque a caixa para aceitar.",
            ));
        }
        let data = self
            .terms_repository
            .record(user.user_id, &request.version, clock::now())
            .await?;
        Ok(AcceptTermsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryTermsRepository;
    use crate::application::usecases::terms::TermsCheck;

    #[tokio::test]
    async fn only_the_version_shown_is_accepted_and_only_for_the_caller() {
        let terms_repository = Arc::new(InMemoryTermsRepository::default());
        let schedule = TermsSchedule::parse("1.0@2026-01-01,1.1@2026-02-01").unwrap();
        let check = TermsCheck {
            schedule: schedule.clone(),
            terms_repository: terms_repository.clone(),
        };
        let use_case = AcceptTermsUseCase {
            schedule,
            terms_repository,
        };
        let person = || SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let [ana, bia] = [person(), person()];
        let accept = |version: &str, accepted| {
            let version = version.to_string();
            use_case.handle(ana, AcceptTermsRequest { version, accepted })
        };

        for (version, accepted, status) in [
            ("1.0", true, 409),
            ("0.1", true, 409),
            ("", true, 409),
            ("1.1", false, 422),
        ] {
            let refused = accept(version, accepted).await.unwrap_err();
            assert_eq!(refused.status().as_u16(), status, "{version}");
        }
        assert!(check.is_outdated(ana.user_id).await.unwrap());

        let first = accept("1.1", true).await.unwrap().data;
        assert_eq!(accept("1.1", true).await.unwrap().data, first);
        assert!(!check.is_outdated(ana.user_id).await.unwrap());
        assert!(check.is_outdated(bia.user_id).await.unwrap());
    }
}
