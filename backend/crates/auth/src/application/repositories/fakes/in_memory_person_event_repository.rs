use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::PersonEventRepository;
use crate::enterprise::entities::PersonEvent;

pub struct InMemoryPersonEventRepository {
    pub events: Vec<PersonEvent>,
}

#[async_trait]
impl PersonEventRepository for InMemoryPersonEventRepository {
    async fn list(
        &self,
        user_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<PersonEvent>, u64), UseCaseError> {
        let own = self.events.iter().filter(|event| event.user_id == user_id);
        let own: Vec<PersonEvent> = own.cloned().collect();
        let total = own.len() as u64;
        Ok((own, total))
    }
}
