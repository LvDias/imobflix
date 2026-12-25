use std::sync::Arc;

use auth::{
    EmailGateway, EvolutionWhatsAppGateway, InMemoryEmailGateway, InMemoryWhatsAppGateway,
    MailpitGateway, ResendEmailGateway, WhatsAppGateway, WhatsAppMode,
};

const MIN_WEBHOOK_KEY_LENGTH: usize = 32;

pub struct Gateways {
    pub email: Arc<dyn EmailGateway>,
    pub whatsapp: Arc<dyn WhatsAppGateway>,
    pub evolution_webhook_key: Option<String>,
}

pub fn gateways(
    development: bool,
    var: impl Fn(&str) -> Option<String>,
) -> Result<Gateways, String> {
    let required = |name: &str| var(name).ok_or_else(|| format!("{name} is required"));

    let email: Arc<dyn EmailGateway> = match var("EMAIL_GATEWAY").as_deref() {
        Some("resend") => Arc::new(ResendEmailGateway::new(
            &required("RESEND_API_KEY")?,
            &required("EMAIL_FROM")?,
            var("NEXT_PUBLIC_SUPPORT_EMAIL").map(|address| address.trim().to_string()),
        )?),
        Some("mailpit") if development => Arc::new(MailpitGateway::new(&required("MAILPIT_URL")?)?),
        None if development => Arc::new(InMemoryEmailGateway::default()),
        _ => {
            return Err(
                "EMAIL_GATEWAY must be resend (mailpit or empty only with APP_ENV=development)"
                    .into(),
            );
        }
    };

    let mode = match var("WHATSAPP_GATEWAY").as_deref() {
        Some("cloud_api") => WhatsAppMode::CloudApi,
        Some("baileys") => WhatsAppMode::Baileys,
        Some("mailpit") if development => {
            return Ok(Gateways {
                email,
                whatsapp: Arc::new(MailpitGateway::new(&required("MAILPIT_URL")?)?),
                evolution_webhook_key: None,
            });
        }
        None if development => {
            return Ok(Gateways {
                email,
                whatsapp: Arc::new(InMemoryWhatsAppGateway::default()),
                evolution_webhook_key: None,
            });
        }
        _ => {
            return Err(
                "WHATSAPP_GATEWAY must be cloud_api or baileys (mailpit or empty only with APP_ENV=development)"
                    .into(),
            );
        }
    };
    let webhook_key = required("EVOLUTION_WEBHOOK_KEY")?;
    if webhook_key.len() < MIN_WEBHOOK_KEY_LENGTH {
        return Err(format!(
            "EVOLUTION_WEBHOOK_KEY must have at least {MIN_WEBHOOK_KEY_LENGTH} characters"
        ));
    }
    Ok(Gateways {
        email,
        whatsapp: Arc::new(EvolutionWhatsAppGateway::new(
            &required("EVOLUTION_URL")?,
            &required("EVOLUTION_INSTANCE")?,
            &required("EVOLUTION_API_KEY")?,
            mode,
        )?),
        evolution_webhook_key: Some(webhook_key),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: [(&str, &str); 8] = [
        ("EMAIL_GATEWAY", "resend"),
        ("RESEND_API_KEY", "re_invented"),
        ("EMAIL_FROM", "Imobflix <no-reply@mail.example.com>"),
        ("WHATSAPP_GATEWAY", "cloud_api"),
        ("EVOLUTION_URL", "http://evolution:8080"),
        ("EVOLUTION_INSTANCE", "otp"),
        ("EVOLUTION_API_KEY", "instance-key"),
        ("EVOLUTION_WEBHOOK_KEY", "0123456789abcdef0123456789abcdef"),
    ];

    fn start(development: bool, vars: &[(&str, &str)]) -> Result<Gateways, String> {
        gateways(development, |name| {
            let found = vars.iter().rev().find(|(key, _)| *key == name)?;
            (!found.1.is_empty()).then(|| found.1.to_string())
        })
    }

    fn real_with(name: &'static str, value: &'static str) -> Vec<(&'static str, &'static str)> {
        [REAL.as_slice(), &[(name, value)]].concat()
    }

    #[test]
    fn both_whatsapp_modes_start_in_every_environment() {
        for development in [true, false] {
            for mode in ["cloud_api", "baileys"] {
                let gateways = start(development, &real_with("WHATSAPP_GATEWAY", mode)).unwrap();
                assert!(gateways.evolution_webhook_key.is_some());
            }
        }
    }

    #[test]
    fn in_memory_and_mailpit_gateways_stop_the_startup_outside_development() {
        let mailpit = ("MAILPIT_URL", "http://mailpit:8025");
        for name in ["EMAIL_GATEWAY", "WHATSAPP_GATEWAY"] {
            for value in ["", "mailpit"] {
                let vars = [real_with(name, value), vec![mailpit]].concat();
                assert!(start(true, &vars).is_ok(), "{name}={value}");
                assert!(start(false, &vars).is_err(), "{name}={value}");
            }
            assert!(start(true, &real_with(name, "sms")).is_err());
            assert!(start(true, &real_with(name, "mailpit")).is_err());
        }
        assert!(start(true, &[]).is_ok());
        assert!(start(false, &[]).is_err());
    }

    #[test]
    fn a_real_gateway_needs_every_variable_and_errors_hide_values() {
        for (name, _) in REAL {
            let error = start(false, &real_with(name, "")).err().unwrap();
            assert!(error.contains(name), "{error}");
        }
        let short = start(false, &real_with("EVOLUTION_WEBHOOK_KEY", "short-key"));
        assert!(!short.err().unwrap().contains("short-key"));
        for name in ["RESEND_API_KEY", "EVOLUTION_API_KEY"] {
            let error = start(false, &real_with(name, "bad\nkey")).err().unwrap();
            assert!(!error.contains("bad"), "{error}");
        }
    }
}
