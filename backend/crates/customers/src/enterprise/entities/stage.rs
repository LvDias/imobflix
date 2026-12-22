use uuid::Uuid;

use crate::enterprise::value_objects::StageKind;

const FIRST_STAGES: [(StageKind, &str, i32); 7] = [
    (StageKind::New, "Novo", 0),
    (StageKind::Open, "Em contato", 1),
    (StageKind::Open, "Visita", 2),
    (StageKind::Open, "Proposta", 3),
    (StageKind::Documentation, "Documentação", 4),
    (StageKind::Closed, "Fechado", 1000),
    (StageKind::Lost, "Perdido", 1001),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    id: Uuid,
    workspace_id: Uuid,
    kind: StageKind,
    name: String,
    position: i32,
}

impl Stage {
    pub fn first_of(workspace_id: Uuid) -> Vec<Self> {
        FIRST_STAGES
            .into_iter()
            .map(|(kind, name, position)| {
                Self::restore(
                    Uuid::now_v7(),
                    workspace_id,
                    kind,
                    name.to_string(),
                    position,
                )
            })
            .collect()
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        kind: StageKind,
        name: String,
        position: i32,
    ) -> Self {
        Self {
            id,
            workspace_id,
            kind,
            name,
            position,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn kind(&self) -> StageKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn position(&self) -> i32 {
        self.position
    }
}
