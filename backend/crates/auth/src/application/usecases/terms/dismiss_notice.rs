use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::TermsSchedule;

pub struct DismissTermsNoticeRequest {
    pub version: String,
}

pub struct DismissTermsNoticeUseCase {
    pub schedule: TermsSchedule,
    pub terms_repository: Arc<dyn TermsRepository>,
}

impl DismissTermsNoticeUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: DismissTermsNoticeRequest,
    ) -> Result<(), UseCaseError> {
        let now = clock::now();
        let mut notices = self.schedule.notices(clock::business_date(now));
        if !notices.any(|notice| notice.version == request.version) {
            return Err(UseCaseError::Refused(
                "Este aviso não vale mais. Atualize a página.".into(),
            ));
        }
        self.terms_repository
            .record_seen_notice(user.user_id, &request.version, now)
            .await
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryTermsRepository;
    use crate::application::usecases::terms::TermsCheck;

    #[tokio::test]
    async fn a_person_dismisses_only_their_own_notice_and_accepts_nothing_with_it() {
        let terms_repository = Arc::new(InMemoryTermsRepository::default());
        let schedule =
            TermsSchedule::parse("1.0@2026-01-01:notice,1.1@2998-01-01,1.2@2999-01-01:notice")
                .unwrap();
        let check = TermsCheck {
            schedule: schedule.clone(),
            terms_repository: terms_repository.clone(),
        };
        let use_case = DismissTermsNoticeUseCase {
            schedule,
            terms_repository: terms_repository.clone(),
        };
        let person = || SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let [ana, bia] = [person(), person()];
        let dismiss = |version: &str| {
            let version = version.to_string();
            use_case.handle(ana, DismissTermsNoticeRequest { version })
        };

        for version in ["", "0.1", "1.1", "1.2"] {
            let refused = dismiss(version).await.unwrap_err();
            assert_eq!(refused.status().as_u16(), 409, "{version}");
        }
        let shown = check.unseen_notice(ana.user_id).await.unwrap().unwrap();
        assert_eq!(shown.version, "1.0");
        dismiss("1.0").await.unwrap();
        assert_eq!(check.unseen_notice(ana.user_id).await.unwrap(), None);
        assert!(check.unseen_notice(bia.user_id).await.unwrap().is_some());
        let accepted = terms_repository.accepted_versions(ana.user_id).await;
        assert!(accepted.unwrap().is_empty());
    }
}
