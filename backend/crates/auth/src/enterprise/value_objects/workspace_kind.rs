use shared_kernel::{DocumentType, UseCaseError};

use super::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceKind {
    Individual,
    Agency,
}

impl WorkspaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceKind::Individual => "individual",
            WorkspaceKind::Agency => "agency",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [WorkspaceKind::Individual, WorkspaceKind::Agency]
            .into_iter()
            .find(|kind| kind.as_str() == value)
    }

    pub fn ensure_accepts_holder(self, document_type: DocumentType) -> Result<(), UseCaseError> {
        if self == WorkspaceKind::Agency && document_type != DocumentType::Cnpj {
            return Err(UseCaseError::validation(
                "document_type",
                "A conta de imobiliária precisa de um CNPJ.",
            ));
        }
        Ok(())
    }

    pub fn ensure_accepts_role(self, role: Role) -> Result<(), UseCaseError> {
        if self == WorkspaceKind::Agency && matches!(role, Role::Finance | Role::Assistant) {
            return Err(UseCaseError::validation(
                "role",
                "Em uma imobiliária, escolha Corretor ou Administrador.",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_agency_limits_the_document_and_the_roles() {
        let [individual, agency] =
            ["individual", "agency"].map(|kind| WorkspaceKind::parse(kind).unwrap());
        for value in ["", "Agency", "team"] {
            assert_eq!(WorkspaceKind::parse(value), None);
        }

        for document_type in [DocumentType::Cpf, DocumentType::Cnpj] {
            assert!(individual.ensure_accepts_holder(document_type).is_ok());
        }
        assert!(agency.ensure_accepts_holder(DocumentType::Cnpj).is_ok());
        let refused = agency.ensure_accepts_holder(DocumentType::Cpf).unwrap_err();
        assert_eq!(refused.body().error.field.as_deref(), Some("document_type"));

        for role in Role::ALL {
            assert!(individual.ensure_accepts_role(role).is_ok());
            assert_eq!(
                agency.ensure_accepts_role(role).is_ok(),
                matches!(role, Role::Owner | Role::Admin | Role::Broker),
                "{role:?}"
            );
        }
    }
}
