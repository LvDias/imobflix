use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::repositories::traits::StatementImportRepository;

pub struct CleanUpStatementImportsUseCase {
    statement_import_repository: Arc<dyn StatementImportRepository>,
}

impl CleanUpStatementImportsUseCase {
    pub fn new(statement_import_repository: Arc<dyn StatementImportRepository>) -> Self {
        Self {
            statement_import_repository,
        }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        self.statement_import_repository.clean_up(now).await
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::usecases::statement_import::scene::{NOW, OFX, Scene};

    #[tokio::test]
    async fn only_what_expired_is_deleted() {
        let scene = Scene::new();
        scene.upload(OFX).await.unwrap();
        let clean_up = CleanUpStatementImportsUseCase::new(scene.statements.clone());
        let expiry = NOW + Duration::hours(24);
        clean_up.handle(expiry - Duration::SECOND).await.unwrap();
        assert_eq!(scene.statements.statements().len(), 1);
        clean_up.handle(expiry).await.unwrap();
        assert!(scene.statements.statements().is_empty());
    }
}
