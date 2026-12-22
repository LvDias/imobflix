use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::rate_limiter::RateLimiter;
use crate::enterprise::value_objects::{Email, RateLimit};

pub struct RequestPasswordRecoveryRequest {
    pub email: String,
}

pub struct RequestPasswordRecoveryResponse {
    pub data: Email,
}

pub struct RequestPasswordRecoveryUseCase {
    pub rate_limiter: Arc<RateLimiter>,
    pub emails_per_address: RateLimit,
}

impl RequestPasswordRecoveryUseCase {
    pub async fn handle(
        &self,
        request: RequestPasswordRecoveryRequest,
    ) -> Result<RequestPasswordRecoveryResponse, UseCaseError> {
        let email = Email::parse(&request.email)?;
        let _ = self
            .rate_limiter
            .reserve(
                &[(self.emails_per_address, email.normalized())],
                clock::now(),
            )
            .await?;
        Ok(RequestPasswordRecoveryResponse { data: email })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::limits::AuthLimits;
    use crate::application::repositories::fakes::InMemoryRateLimitRepository;
    use crate::test_support::secrets;

    #[tokio::test]
    async fn three_requests_per_hour_count_every_spelling_of_the_address() {
        let use_case = RequestPasswordRecoveryUseCase {
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            emails_per_address: AuthLimits::default().recovery_emails_per_email,
        };
        let request = async |email: &str| {
            let email = email.to_string();
            let response = use_case.handle(RequestPasswordRecoveryRequest { email });
            response.await.map(|_| ())
        };

        for email in [
            "anasilva@gmail.com",
            "Ana.Silva@gmail.com",
            "ana.silva+x@gmail.com",
        ] {
            request(email).await.unwrap();
        }
        let refused = request("anasilva@gmail.com").await.unwrap_err();
        assert!(matches!(refused, UseCaseError::RateLimited { .. }));
        request("bia@gmail.com").await.unwrap();
        assert_eq!(request("ana").await.unwrap_err().status().as_u16(), 422);
    }
}
