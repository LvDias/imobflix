use shared_kernel::UseCaseError;
use uuid::Uuid;

const MAX_OWNERS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnersChange {
    pub added: Vec<Uuid>,
    pub removed: Vec<Uuid>,
}

impl OwnersChange {
    pub fn between(before: &[Uuid], after: &[Uuid]) -> Result<Self, UseCaseError> {
        let refuse = |message| Err(UseCaseError::validation("contact_ids", message));
        if after.len() > MAX_OWNERS {
            return refuse("Um imóvel tem no máximo 10 proprietários.");
        }
        let repeats = |(index, id): (usize, &Uuid)| after[..index].contains(id);
        if after.iter().enumerate().any(repeats) {
            return refuse("Escolha cada proprietário uma vez.");
        }
        let missing_in = |ids: &[Uuid], others: &[Uuid]| {
            let missing = ids.iter().filter(|id| !others.contains(id));
            missing.copied().collect()
        };
        Ok(Self {
            added: missing_in(after, before),
            removed: missing_in(before, after),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_has_from_zero_to_ten_different_owners() {
        let ids: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();
        let change = OwnersChange::between(&ids[..2], &ids[1..3]).unwrap();
        assert_eq!((change.added, change.removed), (vec![ids[2]], vec![ids[0]]));
        assert!(
            OwnersChange::between(&ids[..2], &[ids[1], ids[0]])
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            OwnersChange::between(&ids[..1], &[]).unwrap().removed,
            ids[..1]
        );
        assert_eq!(
            OwnersChange::between(&[], &ids[..10]).unwrap().added.len(),
            10
        );
        for refused in [&ids[..], &[ids[0], ids[0]]] {
            let error = OwnersChange::between(&[], refused).unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some("contact_ids"));
        }
    }
}
