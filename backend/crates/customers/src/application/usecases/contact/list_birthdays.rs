use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, Duration};

use crate::application::repositories::traits::{BirthdayContact, ContactRepository};

const DAYS_AHEAD: Duration = Duration::days(30);

pub struct ListBirthdaysRequest {
    /// Without it, from today to `DAYS_AHEAD`.
    pub period: Option<(Date, Date)>,
    pub page: PageRequest,
}

pub struct ListBirthdaysResponse {
    pub data: Vec<BirthdayContact>,
    pub meta: PageMeta,
}

pub struct ListBirthdaysUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl ListBirthdaysUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBirthdaysRequest,
    ) -> Result<ListBirthdaysResponse, UseCaseError> {
        actor.require("customer:read")?;

        let (from, to) = request.period.unwrap_or_else(|| {
            let today = clock::business_date(clock::now());
            (today, today + DAYS_AHEAD)
        });
        let (data, total) = self
            .contact_repository
            .list_birthdays(actor.into(), from, to, request.page)
            .await?;

        Ok(ListBirthdaysResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::enterprise::value_objects::birthday;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn shows_from_today_to_thirty_days_ahead_for_who_reads_customers() {
        let workspace_id = Uuid::now_v7();
        let today = clock::business_date(clock::now());
        let born = |days: i64| {
            let on = today + Duration::days(days);
            let data = ContactData {
                name: format!("{days}"),
                birth_date: Some(birthday::in_year(on, on.year() - 40)),
                ..full_contact_data()
            };
            Contact::new(workspace_id, data, clock::now()).unwrap()
        };
        let repository = [-1, 0, 30, 32]
            .into_iter()
            .fold(InMemoryContactRepository::default(), |all, days| {
                all.with(&born(days))
            });
        let use_case = ListBirthdaysUseCase::new(Arc::new(repository));
        let request = |period| ListBirthdaysRequest {
            period,
            page: PageRequest::default(),
        };

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, request(None)).await.unwrap();
        let names: Vec<&str> = found.data.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["0", "30"]);
        assert_eq!(found.meta.total, 2);
        let yesterday = today - Duration::days(1);
        let period = request(Some((yesterday, today)));
        let found = use_case.handle(&reader, period).await.unwrap();
        let names: Vec<&str> = found.data.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["-1", "0"]);

        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, request(None)).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
