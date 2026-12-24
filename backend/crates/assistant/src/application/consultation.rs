use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, FINANCE_ENTITY_PREFIX, OutboxEvent, UseCaseError,
};
use uuid::Uuid;

use crate::enterprise::entities::{LinkedRecord, RecordKind};

/// One call of a tool, as the audit keeps it: never the question, the answer nor what was read.
#[derive(Debug, Clone, Copy)]
pub struct Consultation<'a> {
    pub tool: &'static str,
    pub is_finance: bool,
    pub result: &'static str,
    pub records: &'a [LinkedRecord],
}

impl Consultation<'_> {
    pub fn into_event(self, actor: &Actor) -> Result<OutboxEvent, UseCaseError> {
        let ids = |kind: RecordKind| -> Vec<String> {
            let records = self.records.iter().filter(|record| record.kind == kind);
            records.map(|record| record.id.to_string()).collect()
        };
        let changes = [
            ("contacts", RecordKind::Contact),
            ("deals", RecordKind::Deal),
            ("books", RecordKind::Book),
        ]
        .into_iter()
        .map(|(name, kind)| (name, ids(kind)))
        .filter(|(_, ids)| !ids.is_empty())
        .fold(
            AuditChanges::new()
                .value("tool", self.tool)
                .value("result", self.result),
            |changes, (name, ids)| changes.value(name, ids),
        );
        let prefix = if self.is_finance {
            FINANCE_ENTITY_PREFIX
        } else {
            ""
        };
        AuditEntry::new(
            actor,
            AuditAction::Consulted,
            &format!("{prefix}assistant_consultation"),
            Uuid::now_v7(),
            changes,
        )
        .into_event(actor.workspace_id())
    }
}

pub fn result_of<T>(answer: &Result<T, UseCaseError>) -> &'static str {
    match answer {
        Ok(_) => "read",
        Err(UseCaseError::NotFound(_)) => "not_found",
        Err(UseCaseError::Forbidden | UseCaseError::Unauthorized) => "refused",
        Err(UseCaseError::Validation { .. }) => "invalid",
        Err(_) => "failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_answer_has_its_own_result() {
        assert_eq!(result_of(&Ok(())), "read");
        for (error, result) in [
            (UseCaseError::NotFound("record"), "not_found"),
            (UseCaseError::Forbidden, "refused"),
            (UseCaseError::Unauthorized, "refused"),
            (UseCaseError::validation("id", "Valor inválido."), "invalid"),
            (UseCaseError::Internal("x".into()), "failed"),
        ] {
            assert_eq!(result_of(&Err::<(), _>(error)), result);
        }
    }
}
