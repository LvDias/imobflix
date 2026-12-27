use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::{self, LONG, SHORT};
use crate::enterprise::value_objects::{LeadIntent, SiteAddress};

const MAX_SITES: usize = 10;
pub const SITE_FORM_NOTICE: &str = "Com o envio, também ficam guardados o endereço desta página e a campanha que trouxe você até ela.";
/// The form of the site that we host does not store the campaign.
pub const BROKER_SITE_NOTICE: &str = "Com o envio, também ficam guardados o endereço desta página e, se for de um imóvel, qual é ele.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadFormData {
    pub name: String,
    pub intent: LeadIntent,
    pub sites: Vec<SiteAddress>,
    pub consent_text: String,
    pub notice: Option<String>,
    pub policy_url: Option<String>,
    pub policy_name: Option<String>,
    pub is_active: bool,
}

impl LeadFormData {
    fn validated(self) -> Result<Self, UseCaseError> {
        let consent = text::paragraph("consent_text", Some(self.consent_text), LONG)?;
        let mut sites: Vec<SiteAddress> = Vec::new();
        for site in self.sites {
            if !sites.contains(&site) {
                sites.push(site);
            }
        }
        if !(1..=MAX_SITES).contains(&sites.len()) {
            return Err(UseCaseError::validation(
                "sites",
                "Informe de 1 a 10 endereços do site.",
            ));
        }
        let policy_url = text::policy_url(self.policy_url)?;
        Ok(Self {
            name: text::required("name", self.name, SHORT, "Dê um nome ao formulário.")?,
            consent_text: consent.ok_or_else(|| {
                UseCaseError::validation("consent_text", "Escreva o texto de autorização.")
            })?,
            sites,
            policy_name: self.policy_name.filter(|_| policy_url.is_some()),
            policy_url,
            ..self
        })
    }

    fn shown(&self) -> (&str, [Option<&str>; 3]) {
        let below = [&self.notice, &self.policy_url, &self.policy_name];
        (&self.consent_text, below.map(Option::as_deref))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadForm {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    key: Uuid,
    consent_version: i32,
    data: LeadFormData,
}

impl LeadForm {
    pub fn new(workspace_id: Uuid, data: LeadFormData) -> Result<Self, UseCaseError> {
        Self::with_notice(workspace_id, data, SITE_FORM_NOTICE)
    }

    pub fn of_broker_site(workspace_id: Uuid, data: LeadFormData) -> Result<Self, UseCaseError> {
        Self::with_notice(workspace_id, data, BROKER_SITE_NOTICE)
    }

    fn with_notice(
        workspace_id: Uuid,
        data: LeadFormData,
        notice: &str,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            version: 1,
            key: Uuid::now_v7(),
            consent_version: 1,
            data: LeadFormData {
                notice: Some(notice.into()),
                ..data.validated()?
            },
        })
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        version: i64,
        key: Uuid,
        consent_version: i32,
        data: LeadFormData,
    ) -> Self {
        Self {
            id,
            workspace_id,
            version,
            key,
            consent_version,
            data,
        }
    }

    pub fn updated(
        &self,
        data: LeadFormData,
        public_name: Option<String>,
    ) -> Result<Self, UseCaseError> {
        self.changed_to(data, public_name, SITE_FORM_NOTICE)
    }

    pub fn updated_of_broker_site(
        &self,
        data: LeadFormData,
        public_name: Option<String>,
    ) -> Result<Self, UseCaseError> {
        self.changed_to(data, public_name, BROKER_SITE_NOTICE)
    }

    /// Every new number has the `notice` of today.
    fn changed_to(
        &self,
        data: LeadFormData,
        public_name: Option<String>,
        notice: &str,
    ) -> Result<Self, UseCaseError> {
        let mut data = data.validated()?;
        let new_text = data.shown() != self.data.shown();
        if new_text {
            data.notice = Some(notice.into());
            data.policy_name = public_name.filter(|_| data.policy_url.is_some());
        }
        Ok(Self {
            version: self.version + 1,
            consent_version: self.consent_version + i32::from(new_text),
            data,
            ..self.clone()
        })
    }

    pub fn with_new_key(&self) -> Self {
        Self {
            version: self.version + 1,
            key: Uuid::now_v7(),
            ..self.clone()
        }
    }

    pub fn site(&self, origin: &str) -> Option<&SiteAddress> {
        self.data.sites.iter().find(|site| site.origin() == origin)
    }

    pub fn had_consent(&self, version: i32) -> bool {
        (1..=self.consent_version).contains(&version)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn key(&self) -> Uuid {
        self.key
    }

    pub fn consent_version(&self) -> i32 {
        self.consent_version
    }

    pub fn data(&self) -> &LeadFormData {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::lead_form_data;

    #[test]
    fn only_what_the_visitor_reads_makes_a_new_number_and_the_old_ones_stay_valid() {
        let form = LeadForm::new(Uuid::now_v7(), lead_form_data()).unwrap();
        let name = || Some("Ana Imóveis".to_string());
        let renamed = LeadFormData {
            name: "Outro".into(),
            ..lead_form_data()
        };
        assert_eq!(form.updated(renamed, name()).unwrap().consent_version(), 1);
        let linked = LeadFormData {
            policy_url: Some("https://exemplo.com.br/privacidade".into()),
            ..lead_form_data()
        };
        let changed = form.updated(linked, name()).unwrap();
        assert_eq!(changed.consent_version(), 2);
        assert_eq!(changed.data().policy_name, name());
        let same = changed.updated(changed.data().clone(), None).unwrap();
        assert_eq!((same.consent_version(), same.data()), (2, changed.data()));
        let reworded = LeadFormData {
            consent_text: "Outro texto".into(),
            ..lead_form_data()
        };
        let reworded = form.updated(reworded, name()).unwrap();
        assert_eq!((reworded.version(), reworded.consent_version()), (2, 2));
        assert_eq!(reworded.data().policy_name, None);
        for (version, had) in [(-1, false), (0, false), (1, true), (2, true), (3, false)] {
            assert_eq!(reworded.had_consent(version), had, "{version}");
        }
        assert_ne!(form.with_new_key().key(), form.key());
    }

    #[test]
    fn the_policy_is_an_https_link_without_quotes() {
        let with = |url: &str| {
            let data = LeadFormData {
                policy_url: Some(url.into()),
                ..lead_form_data()
            };
            LeadForm::new(Uuid::now_v7(), data)
        };
        let base = "https://exemplo.com.br/";
        let longest = format!("{base}{}", "a".repeat(500 - base.len()));
        for (typed, kept) in [
            (" ", None),
            (
                " https://exemplo.com.br/a?b=c ",
                Some("https://exemplo.com.br/a?b=c"),
            ),
            (&longest, Some(longest.as_str())),
        ] {
            let form = with(typed).unwrap();
            assert_eq!(form.data().policy_url.as_deref(), kept);
        }
        for refused in [
            "http://exemplo.com.br",
            "javascript:alert(1)",
            "exemplo.com.br",
            "https://",
            "https://ana@exemplo.com.br",
            "https://exemplo.com.br/\" onclick=\"x",
            "https://exemplo.com.br/\"x",
            "https://exemplo.com.br/'x",
            "https://exemplo.com.br/<b>",
            &format!("{longest}a"),
        ] {
            let error = with(refused).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("policy_url"), "{refused}");
        }
    }

    #[test]
    fn a_form_needs_name_text_and_one_to_ten_sites() {
        let site = |index: usize| SiteAddress::parse(&format!("https://s{index}.example")).unwrap();
        let repeated = LeadFormData {
            sites: vec![site(1), site(1)],
            ..lead_form_data()
        };
        let form = LeadForm::new(Uuid::now_v7(), repeated).unwrap();
        assert_eq!(form.data().sites, [site(1)]);
        assert!(form.site("https://s1.example").is_some());
        assert!(form.site("https://s2.example").is_none());
        for (field, data) in [
            (
                "name",
                LeadFormData {
                    name: " ".into(),
                    ..lead_form_data()
                },
            ),
            (
                "consent_text",
                LeadFormData {
                    consent_text: " ".into(),
                    ..lead_form_data()
                },
            ),
            (
                "sites",
                LeadFormData {
                    sites: Vec::new(),
                    ..lead_form_data()
                },
            ),
            (
                "sites",
                LeadFormData {
                    sites: (0..11).map(site).collect(),
                    ..lead_form_data()
                },
            ),
        ] {
            let error = LeadForm::new(Uuid::now_v7(), data).unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }
}
