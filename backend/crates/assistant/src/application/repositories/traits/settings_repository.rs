use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Acceptance, AccountChoice, PersonalBooksChoice};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn latest_choice(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<AccountChoice>, UseCaseError>;

    async fn has_accepted(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        text_version: i16,
    ) -> Result<bool, UseCaseError>;

    async fn choose(&self, choice: &AccountChoice, event: &OutboxEvent)
    -> Result<(), UseCaseError>;

    async fn accept(
        &self,
        acceptance: &Acceptance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Turning the chat off ends this choice: on again, it starts off.
    async fn are_personal_books_on(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    async fn choose_personal_books(
        &self,
        choice: &PersonalBooksChoice,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
