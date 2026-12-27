use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use customers::{SiteLeadEmail, SiteLeadMailer};
use shared_kernel::UseCaseError;
use sites::SiteSwitches;
use sqlx::PgPool;

use crate::waiting_mailer::id_of;

pub struct EmailSiteLeadMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
    /// `None`: there are no sites here.
    pub switches: Option<SiteSwitches>,
}

#[async_trait]
impl SiteLeadMailer for EmailSiteLeadMailer {
    async fn send(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError> {
        let account = email.workspace_id;
        let nobody = UseCaseError::NotFound("site");
        let switches = self.switches.as_ref();
        if !switches.is_some_and(|switches| switches.accounts.contains(&account)) {
            return Err(nobody);
        }
        let to: String = sqlx::query_scalar(
            "SELECT u.email FROM sites.sites s JOIN auth.workspaces w ON w.id = s.workspace_id \
             JOIN auth.members m ON m.workspace_id = w.id AND m.role = 'owner' AND m.deleted_at IS NULL \
             JOIN auth.users u ON u.id = m.user_id \
             WHERE s.workspace_id = $1 AND s.is_on AND w.suspended_at IS NULL AND u.deleted_at IS NULL",
        )
        .bind(account)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(nobody)?;
        let message = EmailMessage {
            id: id_of(&format!(
                "site-lead {account} {} {to}",
                email.waiting_since.unix_timestamp_nanos()
            )),
            takes_replies: true,
            to,
            subject: "Chegou um pedido de contato pelo seu site".into(),
            text: format!(
                "Abra Negócios para ver.\n\n{}/negocios?conta={account}\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n",
                self.web_url
            ),
        };
        self.email_gateway.send(&message).await
    }
}
