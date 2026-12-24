use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::SettingsRepository;
use crate::enterprise::entities::{Acceptance, AccountChoice, PersonalBooksChoice};

#[derive(Default)]
pub struct InMemorySettingsRepository {
    pub choices: Mutex<Vec<AccountChoice>>,
    pub acceptances: Mutex<Vec<Acceptance>>,
    pub personal_books: Mutex<Vec<PersonalBooksChoice>>,
    pub events: Mutex<Vec<OutboxEvent>>,
}

#[async_trait]
impl SettingsRepository for InMemorySettingsRepository {
    async fn latest_choice(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<AccountChoice>, UseCaseError> {
        let choices = self.choices.lock().unwrap();
        let mut latest = choices.iter().rev();
        Ok(latest
            .find(|choice| choice.workspace_id == workspace_id)
            .cloned())
    }

    async fn has_accepted(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        text_version: i16,
    ) -> Result<bool, UseCaseError> {
        let acceptances = self.acceptances.lock().unwrap();
        Ok(acceptances.iter().any(|acceptance| {
            acceptance.workspace_id == workspace_id
                && acceptance.member_id == member_id
                && acceptance.text_version == text_version
        }))
    }

    async fn choose(
        &self,
        choice: &AccountChoice,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.choices.lock().unwrap().push(choice.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }

    async fn accept(
        &self,
        acceptance: &Acceptance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.acceptances.lock().unwrap().push(acceptance.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }

    async fn are_personal_books_on(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let choices = self.personal_books.lock().unwrap();
        let mut latest = choices.iter().rev();
        let mine = |choice: &&PersonalBooksChoice| {
            choice.workspace_id == workspace_id && choice.member_id == member_id
        };
        let accounts = self.choices.lock().unwrap();
        let was_stopped = |choice: &PersonalBooksChoice| {
            accounts.iter().any(|account| {
                account.workspace_id == workspace_id
                    && !account.enabled
                    && account.chosen_at >= choice.chosen_at
            })
        };
        let latest = latest.find(mine);
        Ok(latest.is_some_and(|choice| choice.enabled && !was_stopped(choice)))
    }

    async fn choose_personal_books(
        &self,
        choice: &PersonalBooksChoice,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.personal_books.lock().unwrap().push(choice.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
