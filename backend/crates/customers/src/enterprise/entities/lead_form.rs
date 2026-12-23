use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::{self, LONG, SHORT};
use crate::enterprise::value_objects::{LeadIntent, SiteAddress};

const MAX_SITES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadFormData {
    pub name: String,
    pub intent: LeadIntent,
    pub sites: Vec<SiteAddress>,
    pub consent_text: String,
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
        Ok(Self {
            name: text::required("name", self.name, SHORT, "Dê um nome ao formulário.")?,
            consent_text: consent.ok_or_else(|| {
                UseCaseError::validation("consent_text", "Escreva o texto de autorização.")
            })?,
            sites,
            ..self
        })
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
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            version: 1,
            key: Uuid::now_v7(),
            consent_version: 1,
            data: data.validated()?,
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

    pub fn updated(&self, data: LeadFormData) -> Result<Self, UseCaseError> {
        let data = data.validated()?;
        let new_text = data.consent_text != self.data.consent_text;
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
    fn only_a_new_text_makes_a_new_consent_and_the_old_ones_stay_valid() {
        let form = LeadForm::new(Uuid::now_v7(), lead_form_data()).unwrap();
        let renamed = LeadFormData {
            name: "Outro".into(),
            ..lead_form_data()
        };
        assert_eq!(form.updated(renamed).unwrap().consent_version(), 1);
        let reworded = LeadFormData {
            consent_text: "Outro texto".into(),
            ..lead_form_data()
        };
        let reworded = form.updated(reworded).unwrap();
        assert_eq!((reworded.version(), reworded.consent_version()), (2, 2));
        for (version, had) in [(-1, false), (0, false), (1, true), (2, true), (3, false)] {
            assert_eq!(reworded.had_consent(version), had, "{version}");
        }
        assert_ne!(form.with_new_key().key(), form.key());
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
