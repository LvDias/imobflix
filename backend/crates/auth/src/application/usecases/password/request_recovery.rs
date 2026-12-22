use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::rate_limiter::RateLimiter;
use crate::enterprise::value_objects::{Email, RateLimit};

pub struct RequestPasswordRecoveryRequest {
    pub email: String,
    pub ip_subject: String,
}

pub struct RequestPasswordRecoveryResponse {
    pub data: Email,
}

pub struct RequestPasswordRecoveryUseCase {
    pub rate_limiter: Arc<RateLimiter>,
    pub emails_per_address: RateLimit,
    pub requests_per_ip: RateLimit,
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
                &[
                    (self.emails_per_address, email.normalized()),
                    (self.requests_per_ip, &request.ip_subject),
                ],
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
    async fn an_hour_allows_three_requests_per_address_in_any_spelling_and_ten_per_ip() {
        let use_case = RequestPasswordRecoveryUseCase {
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            emails_per_address: AuthLimits::default().recovery_emails_per_email,
            requests_per_ip: AuthLimits::default().recovery_requests_per_ip,
        };
        let request = async |email: &str, ip: &str| {
            let (email, ip_subject) = (email.to_string(), ip.to_string());
            let response = use_case.handle(RequestPasswordRecoveryRequest { email, ip_subject });
            response.await.map(|_| ())
        };

        for email in [
            "anasilva@gmail.com",
            "Ana.Silva@gmail.com",
            "ana.silva+x@gmail.com",
        ] {
            request(email, "192.0.2.1").await.unwrap();
        }
        let refused = request("anasilva@gmail.com", "192.0.2.2")
            .await
            .unwrap_err();
        assert!(matches!(refused, UseCaseError::RateLimited { .. }));
        for number in 0..7 {
            let email = format!("pessoa{number}@example.com");
            request(&email, "192.0.2.1").await.unwrap();
        }
        let refused = request("bia@example.com", "192.0.2.1").await.unwrap_err();
        assert!(matches!(refused, UseCaseError::RateLimited { .. }));
        request("bia@example.com", "192.0.2.2").await.unwrap();
        assert_eq!(
            request("ana", "192.0.2.2")
                .await
                .unwrap_err()
                .status()
                .as_u16(),
            422
        );
    }
}
