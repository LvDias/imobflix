use async_trait::async_trait;
use auth::AuthContext;
use customers::PasswordCheck;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct AuthPasswords(pub AuthContext);

#[async_trait]
impl PasswordCheck for AuthPasswords {
    async fn check(
        &self,
        user_id: Uuid,
        password: &str,
        ip_subject: &str,
    ) -> Result<(), UseCaseError> {
        self.0.confirm_password(user_id, password, ip_subject).await
    }
}
