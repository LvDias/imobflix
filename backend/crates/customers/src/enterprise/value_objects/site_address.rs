use shared_kernel::UseCaseError;

use super::text::{self, LONG};

const MAX_HOST: usize = 253;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteAddress(String);

impl SiteAddress {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        origin(value.trim()).map(Self).ok_or_else(|| {
            UseCaseError::validation(
                "sites",
                "Use um endereço que comece com https://, como https://www.seusite.com.br.",
            )
        })
    }

    pub fn restore(origin: String) -> Self {
        Self(origin)
    }

    /// Where our own pages are, from the configuration: a development machine has no https.
    pub fn of_product(web_url: &str) -> Self {
        let (scheme, rest) = web_url.split_once("://").unwrap_or(("https", web_url));
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        Self(format!("{scheme}://{authority}").to_ascii_lowercase())
    }

    pub fn origin(&self) -> &str {
        &self.0
    }

    pub fn page(&self, url: &str) -> Result<String, UseCaseError> {
        let refused = || UseCaseError::validation("page_url", "Endereço da página inválido.");
        let page = url.split(['?', '#']).next().unwrap_or_default().trim();
        let path = page.strip_prefix(self.origin());
        let is_here = path.is_some_and(|path| path.is_empty() || path.starts_with('/'));
        if !is_here && origin(page).as_deref() != Some(self.origin()) {
            return Err(refused());
        }
        text::key("page_url", Some(page.to_string()), LONG)?.ok_or_else(refused)
    }
}

fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok().filter(|port| *port > 0)?),
        None => (authority, 443),
    };
    let is_label = |label: &str| {
        !label.is_empty()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    if host.len() > MAX_HOST || !host.contains('.') || !host.split('.').all(is_label) {
        return None;
    }
    let host = host.to_ascii_lowercase();
    Some(match port {
        443 => format!("https://{host}"),
        port => format!("https://{host}:{port}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_kept_as_the_origin_a_browser_sends() {
        for (value, expected) in [
            ("https://www.exemplo.com.br", "https://www.exemplo.com.br"),
            (
                " HTTPS://WWW.Exemplo.com.br/ ",
                "https://www.exemplo.com.br",
            ),
            (
                "https://exemplo.com.br:443/contato?a=b",
                "https://exemplo.com.br",
            ),
            (
                "https://exemplo.com.br:8443#x",
                "https://exemplo.com.br:8443",
            ),
            (
                "https://xn--imvel-0ra.com.br",
                "https://xn--imvel-0ra.com.br",
            ),
        ] {
            assert_eq!(SiteAddress::parse(value).unwrap().origin(), expected);
        }
        for value in [
            "",
            "null",
            "*",
            "https://",
            "https://*",
            "https://*.exemplo.com.br",
            "https://localhost",
            "https://exemplo..com",
            "https://exemplo.com.",
            "https://exemplo.com:0",
            "https://exemplo.com:x",
            "https://a@exemplo.com",
            "https://exemplo.com\\.outro.com",
            "https://exem plo.com",
            "https://imóvel.com.br",
            "http://exemplo.com",
            "exemplo.com",
            "javascript://exemplo.com",
        ] {
            let error = SiteAddress::parse(value).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("sites"), "{value}");
        }
    }

    #[test]
    fn our_own_pages_have_the_origin_of_the_configuration() {
        for (web_url, page, kept) in [
            (
                "https://exemplo.com",
                "https://exemplo.com/corretor/ana?a=b",
                true,
            ),
            (
                "https://Exemplo.com/",
                "https://exemplo.com/corretor/ana",
                true,
            ),
            (
                "http://localhost:3000",
                "http://localhost:3000/corretor/ana",
                true,
            ),
            ("http://localhost:3000", "http://localhost:3000", true),
            (
                "http://localhost:3000",
                "http://localhost:30001/corretor/ana",
                false,
            ),
            (
                "http://localhost:3000",
                "https://localhost:3000/corretor/ana",
                false,
            ),
            (
                "https://exemplo.com",
                "https://exemplo.com.outro.com/corretor/ana",
                false,
            ),
            (
                "https://exemplo.com",
                "http://exemplo.com/corretor/ana",
                false,
            ),
        ] {
            let stored = SiteAddress::of_product(web_url).page(page).ok();
            let expected = page.split('?').next().filter(|_| kept);
            assert_eq!(stored.as_deref(), expected, "{web_url} {page}");
        }
    }

    #[test]
    fn a_page_belongs_to_the_site_and_loses_what_may_be_personal() {
        let site = SiteAddress::parse("https://exemplo.com").unwrap();
        for (url, expected) in [
            ("https://exemplo.com", "https://exemplo.com"),
            (
                "https://exemplo.com/casa?email=ana@example.com#x",
                "https://exemplo.com/casa",
            ),
        ] {
            assert_eq!(site.page(url).unwrap(), expected);
        }
        let long = format!("https://exemplo.com/{}", "a".repeat(LONG));
        for url in [
            "",
            "/casa",
            "https://exemplo.com.outro.com/",
            "https://exemplo.com:8443/",
            "javascript:alert(1)",
            "https://exemplo.com/a\nb",
            &long,
        ] {
            let error = site.page(url).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("page_url"), "{url}");
        }
    }
}
