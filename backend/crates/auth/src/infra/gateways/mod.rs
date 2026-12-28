mod evolution;
mod mailpit;
mod resend;
#[cfg(test)]
pub mod stub;
mod web_push;

use std::time::Duration;

use reqwest::Client;
use reqwest::header::HeaderValue;
use reqwest::redirect::Policy;

pub use evolution::{EvolutionWhatsAppGateway, WhatsAppMode, message_reference};
pub use mailpit::MailpitGateway;
pub use resend::ResendEmailGateway;
pub use web_push::WebPushGateway;

const USER_AGENT: &str = "backend/1.0";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

fn http_client(timeout: Duration) -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .redirect(Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(timeout)
        .build()
        .map_err(|_| "the HTTP client could not be built".to_string())
}

fn secret_header(value: &str) -> Result<HeaderValue, String> {
    let mut header = HeaderValue::from_str(value)
        .map_err(|_| "a gateway key has characters that do not fit a header".to_string())?;
    header.set_sensitive(true);
    Ok(header)
}

fn code_text(code: &str) -> String {
    format!(
        "Seu código do Imobflix é {code}. Ele vale por 10 minutos. Não passe para ninguém. \
         Se não foi você que pediu, ignore."
    )
}
