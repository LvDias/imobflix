use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::{FunnelKind, SimpleStage, StageKind, text};

const MAX_STAGES: usize = 20;
const MAX_NAME: usize = 40;

type FirstStage = (StageKind, SimpleStage, &'static str, i32);

const SALE_STAGES: [FirstStage; 7] = [
    (StageKind::New, SimpleStage::Received, "Novo", 0),
    (StageKind::Open, SimpleStage::InContact, "Em contato", 1),
    (StageKind::Open, SimpleStage::Visit, "Visita", 2),
    (StageKind::Open, SimpleStage::Proposal, "Proposta", 3),
    (
        StageKind::Documentation,
        SimpleStage::Documentation,
        "Documentação",
        4,
    ),
    (StageKind::Closed, SimpleStage::Closed, "Fechado", 1000),
    (StageKind::Lost, SimpleStage::NotAdvanced, "Perdido", 1001),
];

const RENT_STAGES: [FirstStage; 8] = [
    (StageKind::New, SimpleStage::Received, "Novo", 0),
    (StageKind::Open, SimpleStage::InContact, "Em contato", 1),
    (StageKind::Open, SimpleStage::Visit, "Visita", 2),
    (StageKind::Open, SimpleStage::Proposal, "Proposta", 3),
    (
        StageKind::Open,
        SimpleStage::Documentation,
        "Análise cadastral",
        4,
    ),
    (
        StageKind::Documentation,
        SimpleStage::Documentation,
        "Contrato",
        5,
    ),
    (StageKind::Closed, SimpleStage::Closed, "Alugado", 1000),
    (StageKind::Lost, SimpleStage::NotAdvanced, "Perdido", 1001),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    id: Uuid,
    workspace_id: Uuid,
    funnel: FunnelKind,
    kind: StageKind,
    /// What the captor of a property reads, instead of the name.
    simple: SimpleStage,
    name: String,
    position: i32,
}

impl Stage {
    pub fn first_of(workspace_id: Uuid, funnel: FunnelKind) -> Vec<Self> {
        let stages: &[FirstStage] = match funnel {
            FunnelKind::Sale => &SALE_STAGES,
            FunnelKind::Rent => &RENT_STAGES,
        };
        stages
            .iter()
            .map(|&(kind, simple, name, position)| {
                Self::restore(
                    Uuid::now_v7(),
                    workspace_id,
                    funnel,
                    kind,
                    simple,
                    name.to_string(),
                    position,
                )
            })
            .collect()
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        funnel: FunnelKind,
        kind: StageKind,
        simple: SimpleStage,
        name: String,
        position: i32,
    ) -> Self {
        Self {
            id,
            workspace_id,
            funnel,
            kind,
            simple,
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

    pub fn funnel(&self) -> FunnelKind {
        self.funnel
    }

    pub fn kind(&self) -> StageKind {
        self.kind
    }

    pub fn simple(&self) -> SimpleStage {
        self.simple
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn position(&self) -> i32 {
        self.position
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Funnel {
    workspace_id: Uuid,
    kind: FunnelKind,
    stages: Vec<Stage>,
}

impl Funnel {
    /// One funnel, out of every stage of the account.
    pub fn restore(workspace_id: Uuid, kind: FunnelKind, mut stages: Vec<Stage>) -> Self {
        stages.retain(|stage| stage.funnel == kind);
        Self {
            workspace_id,
            kind,
            stages,
        }
    }

    /// The one that has this stage, and the one of sales when none has it.
    pub fn with(workspace_id: Uuid, stage_id: Option<Uuid>, stages: Vec<Stage>) -> Self {
        let has = |stage: &&Stage| Some(stage.id) == stage_id;
        let kind = stages.iter().find(has).map(Stage::funnel);
        Self::restore(workspace_id, kind.unwrap_or(FunnelKind::Sale), stages)
    }

    pub fn kind(&self) -> FunnelKind {
        self.kind
    }

    /// The one of rentals has none where it is switched off.
    pub fn require_stages(&self) -> Result<(), UseCaseError> {
        if self.stages.is_empty() {
            return Err(UseCaseError::validation(
                "funnel",
                "Esta conta não tem o funil de locação.",
            ));
        }
        Ok(())
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    pub fn find(&self, id: Uuid) -> Option<&Stage> {
        self.stages.iter().find(|stage| stage.id == id)
    }

    pub fn added(&self, name: String) -> Result<(Self, Stage), UseCaseError> {
        let name = stage_name(name)?;
        if self.stages.len() >= MAX_STAGES {
            return Err(UseCaseError::validation(
                "name",
                "O funil chegou a 20 etapas.",
            ));
        }
        let mut middle = self.middle();
        let simple = middle.last().map_or(SimpleStage::InContact, Stage::simple);
        let stage = Stage::restore(
            Uuid::now_v7(),
            self.workspace_id,
            self.kind,
            StageKind::Open,
            simple,
            name,
            middle.len() as i32 + 1,
        );
        middle.push(stage.clone());
        Ok((self.with_middle(middle), stage))
    }

    pub fn renamed(&self, id: Uuid, name: String) -> Result<Self, UseCaseError> {
        self.changeable(id)?;
        let name = stage_name(name)?;
        let mut funnel = self.clone();
        for stage in funnel.stages.iter_mut().filter(|stage| stage.id == id) {
            stage.name = name.clone();
        }
        Ok(funnel)
    }

    pub fn shown_as(&self, id: Uuid, simple: SimpleStage) -> Result<Self, UseCaseError> {
        self.changeable(id)?;
        if !simple.is_chosen() {
            return Err(UseCaseError::validation(
                "simple_stage",
                "Escolha uma das etapas da lista.",
            ));
        }
        let mut funnel = self.clone();
        for stage in funnel.stages.iter_mut().filter(|stage| stage.id == id) {
            stage.simple = simple;
        }
        Ok(funnel)
    }

    pub fn reordered(&self, ids: &[Uuid]) -> Result<Self, UseCaseError> {
        let mut middle = self.middle();
        if self
            .stages
            .iter()
            .any(|stage| stage.kind.is_fixed() && ids.contains(&stage.id))
        {
            return Err(fixed("stage_ids"));
        }
        let same = ids.len() == middle.len() && middle.iter().all(|stage| ids.contains(&stage.id));
        if !same {
            return Err(UseCaseError::Conflict("stage".into()));
        }
        middle.sort_by_key(|stage| ids.iter().position(|id| *id == stage.id));
        Ok(self.with_middle(middle))
    }

    pub fn without(&self, id: Uuid) -> Result<Self, UseCaseError> {
        self.changeable(id)?;
        let mut middle = self.middle();
        middle.retain(|stage| stage.id != id);
        Ok(self.with_middle(middle))
    }

    fn changeable(&self, id: Uuid) -> Result<(), UseCaseError> {
        let stage = self.find(id).ok_or(UseCaseError::NotFound("stage"))?;
        if stage.kind.is_fixed() {
            return Err(fixed("id"));
        }
        Ok(())
    }

    fn middle(&self) -> Vec<Stage> {
        self.stages
            .iter()
            .filter(|stage| !stage.kind.is_fixed())
            .cloned()
            .collect()
    }

    fn with_middle(&self, middle: Vec<Stage>) -> Self {
        let mut stages: Vec<Stage> = self
            .stages
            .iter()
            .filter(|stage| stage.kind.is_fixed())
            .cloned()
            .collect();
        stages.extend(
            middle
                .into_iter()
                .zip(1..)
                .map(|(stage, position)| Stage { position, ..stage }),
        );
        stages.sort_by_key(|stage| stage.position);
        Self {
            workspace_id: self.workspace_id,
            kind: self.kind,
            stages,
        }
    }
}

fn stage_name(name: String) -> Result<String, UseCaseError> {
    text::required("name", name, MAX_NAME, "Dê um nome à etapa.")
}

fn fixed(field: &str) -> UseCaseError {
    UseCaseError::validation(field, "Esta etapa é fixa e não pode ser alterada.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn funnel() -> Funnel {
        let workspace_id = Uuid::now_v7();
        let kind = FunnelKind::Sale;
        Funnel::restore(workspace_id, kind, Stage::first_of(workspace_id, kind))
    }

    fn names(funnel: &Funnel) -> Vec<&str> {
        funnel.stages().iter().map(Stage::name).collect()
    }

    fn field(error: UseCaseError) -> Option<String> {
        assert_eq!(error.status().as_u16(), 422);
        error.body().error.field
    }

    #[test]
    fn each_funnel_has_its_own_stages_and_a_change_stays_in_it() {
        let workspace_id = Uuid::now_v7();
        let every: Vec<Stage> = [FunnelKind::Sale, FunnelKind::Rent]
            .into_iter()
            .flat_map(|kind| Stage::first_of(workspace_id, kind))
            .collect();
        let rent = Funnel::restore(workspace_id, FunnelKind::Rent, every.clone());
        assert_eq!(
            names(&rent),
            [
                "Novo",
                "Em contato",
                "Visita",
                "Proposta",
                "Análise cadastral",
                "Contrato",
                "Alugado",
                "Perdido"
            ]
        );
        let (longer, added) = rent.added("Vistoria".into()).unwrap();
        assert_eq!(added.funnel(), FunnelKind::Rent);
        assert_eq!(longer.kind(), FunnelKind::Rent);
        assert!(
            longer
                .stages()
                .iter()
                .all(|stage| stage.funnel() == FunnelKind::Rent)
        );

        let of = |id| Funnel::with(workspace_id, id, every.clone());
        assert_eq!(of(Some(rent.stages()[2].id())), rent);
        for id in [Some(every[1].id()), Some(Uuid::now_v7()), None] {
            assert_eq!(of(id).kind(), FunnelKind::Sale);
            assert_eq!(of(id).stages().len(), 7);
        }
    }

    #[test]
    fn a_new_stage_enters_right_before_the_end_and_positions_have_no_holes() {
        let funnel = funnel();
        let shorter = funnel.without(funnel.stages()[1].id()).unwrap();
        let (longer, added) = shorter.added(" Vistoria ".into()).unwrap();

        assert_eq!(
            names(&longer),
            [
                "Novo",
                "Visita",
                "Proposta",
                "Documentação",
                "Vistoria",
                "Fechado",
                "Perdido"
            ]
        );
        let positions: Vec<i32> = longer.stages().iter().map(Stage::position).collect();
        assert_eq!(positions, [0, 1, 2, 3, 4, 1000, 1001]);
        assert_eq!(longer.find(added.id()), Some(&added));
    }

    #[test]
    fn the_captor_reads_a_stage_as_the_one_before_it_until_somebody_chooses() {
        let funnel = funnel();
        let (longer, added) = funnel.added("Vistoria".into()).unwrap();
        assert_eq!(added.simple(), SimpleStage::Documentation);
        let chosen = longer.shown_as(added.id(), SimpleStage::Visit).unwrap();
        let mut ids: Vec<Uuid> = chosen.stages()[1..6].iter().map(Stage::id).collect();
        ids.rotate_right(1);
        let moved = chosen.reordered(&ids).unwrap();
        let moved = moved.renamed(added.id(), "Outra".into()).unwrap();
        let of = |funnel: &Funnel| funnel.find(added.id()).map(Stage::simple);
        assert_eq!(of(&moved), Some(SimpleStage::Visit));

        let mut empty = funnel.clone();
        for stage in &funnel.stages()[1..5] {
            empty = empty.without(stage.id()).unwrap();
        }
        let (_, only) = empty.added("Vistoria".into()).unwrap();
        assert_eq!(only.simple(), SimpleStage::InContact);

        for (id, simple) in [
            (funnel.stages()[0].id(), SimpleStage::Visit),
            (funnel.stages()[5].id(), SimpleStage::Closed),
            (funnel.stages()[1].id(), SimpleStage::Received),
            (funnel.stages()[1].id(), SimpleStage::Closed),
            (funnel.stages()[1].id(), SimpleStage::NotAdvanced),
        ] {
            assert!(field(funnel.shown_as(id, simple).unwrap_err()).is_some());
        }
    }

    #[test]
    fn the_funnel_holds_twenty_stages_with_names_of_one_to_forty_characters() {
        let mut full = funnel();
        for index in 7..20 {
            full = full.added(format!("Etapa {index}")).unwrap().0;
        }
        assert_eq!(
            field(full.added("Mais".into()).unwrap_err()),
            Some("name".into())
        );
        assert!(funnel().added("ã".repeat(40)).is_ok());
        for name in [" ".to_string(), "a".repeat(41)] {
            let error = funnel().added(name.clone()).unwrap_err();
            assert_eq!(field(error), Some("name".into()));
            let error = full.renamed(full.stages()[1].id(), name).unwrap_err();
            assert_eq!(field(error), Some("name".into()));
        }
    }

    #[test]
    fn the_fixed_stages_cannot_be_renamed_moved_or_removed() {
        let funnel = funnel();
        for index in [0, 5, 6] {
            let id = funnel.stages()[index].id();
            assert!(field(funnel.renamed(id, "Outra".into()).unwrap_err()).is_some());
            assert!(field(funnel.without(id).unwrap_err()).is_some());
            assert!(field(funnel.reordered(&[id]).unwrap_err()).is_some());
        }
        let unknown = funnel.without(Uuid::now_v7()).unwrap_err();
        assert_eq!(unknown.status().as_u16(), 404);
    }

    #[test]
    fn a_new_order_must_name_every_open_stage_once() {
        let funnel = funnel();
        let mut ids: Vec<Uuid> = funnel.stages()[1..5].iter().map(Stage::id).collect();
        ids.reverse();
        let reordered = funnel.reordered(&ids).unwrap();
        assert_eq!(
            names(&reordered),
            [
                "Novo",
                "Documentação",
                "Proposta",
                "Visita",
                "Em contato",
                "Fechado",
                "Perdido"
            ]
        );
        for ids in [
            vec![],
            ids[1..].to_vec(),
            vec![ids[0], ids[0], ids[1], ids[2]],
            vec![ids[0], ids[1], ids[2], Uuid::now_v7()],
        ] {
            let error = funnel.reordered(&ids).unwrap_err();
            assert_eq!(error.status().as_u16(), 409);
        }
    }
}
