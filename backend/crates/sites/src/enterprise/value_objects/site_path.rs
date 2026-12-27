use super::SiteAddress;

const LISTINGS: &str = "/imoveis";
const ABOUT: &str = "/sobre";
const CONTACT: &str = "/contato";
/// A list with one of these is not for search engines. The purpose and the page are not here: each has a page of its own.
const FILTERS: [&str; 8] = [
    "tipo",
    "cidade",
    "bairro",
    "preco-de",
    "preco-ate",
    "quartos",
    "vagas",
    "ordem",
];

/// What comes before every page of a site. Only this one knows that a site lives in a path of the product.
pub struct SiteBase(String);

impl SiteBase {
    pub fn of(address: &SiteAddress) -> Self {
        Self(format!("/corretor/{address}"))
    }

    pub fn link(&self, page: &SitePage) -> String {
        let Self(base) = self;
        match page {
            SitePage::Home => base.clone(),
            SitePage::Listings { .. } => format!("{base}{LISTINGS}"),
            SitePage::Listing(slug) => format!("{base}{LISTINGS}/{slug}"),
            SitePage::About => format!("{base}{ABOUT}"),
            SitePage::Contact => format!("{base}{CONTACT}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SitePage {
    Home,
    Listings { is_filtered: bool },
    Listing(String),
    About,
    Contact,
}

impl SitePage {
    /// From what comes after the address of the site. What comes after `?` only says whether the list is filtered.
    pub fn parse(path: &str) -> Option<Self> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let path = path.strip_suffix('/').unwrap_or(path);
        match path {
            "" => Some(Self::Home),
            LISTINGS => Some(Self::Listings {
                is_filtered: query.split('&').any(is_filter),
            }),
            ABOUT => Some(Self::About),
            CONTACT => Some(Self::Contact),
            path => path
                .strip_prefix(LISTINGS)?
                .strip_prefix('/')
                .filter(|slug| !slug.is_empty() && !slug.contains('/'))
                .map(|slug| Self::Listing(slug.to_string())),
        }
    }

    pub fn is_filtered(&self) -> bool {
        matches!(self, Self::Listings { is_filtered: true })
    }
}

fn is_filter(pair: &str) -> bool {
    let name = pair.split('=').next().unwrap_or_default();
    FILTERS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_one_link_and_the_link_finds_the_page() {
        let base = SiteBase::of(&SiteAddress::parse("ana-exemplo").unwrap());
        let listings = SitePage::Listings { is_filtered: false };
        for (page, path) in [
            (SitePage::Home, ""),
            (listings, "/imoveis"),
            (
                SitePage::Listing("casa-im-0042".into()),
                "/imoveis/casa-im-0042",
            ),
            (SitePage::About, "/sobre"),
            (SitePage::Contact, "/contato"),
        ] {
            assert_eq!(base.link(&page), format!("/corretor/ana-exemplo{path}"));
            assert_eq!(SitePage::parse(path).as_ref(), Some(&page));
            assert_eq!(SitePage::parse(&format!("{path}/")), Some(page));
        }
        for unknown in [
            "imoveis",
            "//",
            "/imoveis//",
            "/imoveis/a/b",
            "/imoveisx",
            "/Sobre",
            "/admin",
            "/sobre/x",
        ] {
            assert_eq!(SitePage::parse(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_purpose_and_a_page_are_not_filters() {
        for (query, is_filtered) in [
            ("", false),
            ("?finalidade=alugar&pagina=2", false),
            ("?origem=mensagem", false),
            ("?finalidade=comprar&bairro=Centro", true),
            ("?ordem=menor-preco", true),
            ("?tipo", true),
        ] {
            let page = SitePage::parse(&format!("/imoveis{query}")).unwrap();
            assert_eq!(page.is_filtered(), is_filtered, "{query}");
        }
    }
}
