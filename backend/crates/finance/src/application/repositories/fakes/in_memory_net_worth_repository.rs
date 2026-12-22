use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use crate::application::repositories::traits::NetWorthRepository;
use crate::enterprise::entities::NetWorth;

pub struct InMemoryNetWorthRepository {
    pub book_id: Uuid,
    pub today: Date,
    pub worth: NetWorth,
}

#[async_trait]
impl NetWorthRepository for InMemoryNetWorthRepository {
    async fn net_worth(
        &self,
        _workspace_id: Uuid,
        book_id: Uuid,
        today: Date,
    ) -> Result<NetWorth, UseCaseError> {
        assert_eq!((book_id, today), (self.book_id, self.today));
        Ok(self.worth)
    }
}
