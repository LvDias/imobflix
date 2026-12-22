use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::labels_assigned;
use crate::application::repositories::traits::{LabelRepository, LabelTarget};
use crate::enterprise::entities::{Label, unknown_label};

pub struct AssignLabelsRequest {
    pub target: LabelTarget,
    pub add: Vec<Uuid>,
    pub remove: Vec<Uuid>,
}

pub struct AssignLabelsResponse {
    pub data: Vec<Label>,
}

pub struct AssignLabelsUseCase {
    label_repository: Arc<dyn LabelRepository>,
}

impl AssignLabelsUseCase {
    pub fn new(label_repository: Arc<dyn LabelRepository>) -> Self {
        Self { label_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AssignLabelsRequest,
    ) -> Result<AssignLabelsResponse, UseCaseError> {
        actor.require("customer:write")?;

        let (workspace_id, target) = (actor.workspace_id(), request.target);
        let current = self.labels_of(workspace_id, target).await?;
        let known: HashSet<Uuid> = self
            .label_repository
            .list(workspace_id)
            .await?
            .iter()
            .map(|usage| usage.label.id())
            .collect();
        let mut add: HashSet<Uuid> = request.add.into_iter().collect();
        let mut remove: HashSet<Uuid> = request.remove.into_iter().collect();
        for (field, ids) in [("add", &add), ("remove", &remove)] {
            if !ids.is_subset(&known) {
                return Err(unknown_label(field));
            }
        }
        if !add.is_disjoint(&remove) {
            return Err(UseCaseError::validation(
                "remove",
                "A mesma etiqueta não pode entrar e sair.",
            ));
        }
        let used: HashSet<Uuid> = current.iter().map(Label::id).collect();
        add.retain(|id| !used.contains(id));
        remove.retain(|id| used.contains(id));
        if add.is_empty() && remove.is_empty() {
            return Ok(AssignLabelsResponse { data: current });
        }
        let (add, remove) = (sorted(add), sorted(remove));
        self.label_repository
            .assign(workspace_id, target, &add, &remove, &|added, removed| {
                labels_assigned(actor, target, added, removed)
            })
            .await?;

        Ok(AssignLabelsResponse {
            data: self.labels_of(workspace_id, target).await?,
        })
    }

    async fn labels_of(
        &self,
        workspace_id: Uuid,
        target: LabelTarget,
    ) -> Result<Vec<Label>, UseCaseError> {
        self.label_repository
            .list_of(workspace_id, target)
            .await?
            .ok_or_else(|| target.not_found())
    }
}

fn sorted(ids: HashSet<Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = ids.into_iter().collect();
    ids.sort();
    ids
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLabelRepository;
    use crate::enterprise::value_objects::LabelColor;
    use crate::test_support::actor;

    #[tokio::test]
    async fn labels_enter_and_leave_and_only_real_changes_are_audited() {
        let workspace_id = Uuid::now_v7();
        let label = |workspace_id, name: &str| {
            Label::new(workspace_id, name.into(), LabelColor::Red)
                .ok()
                .unwrap()
        };
        let (vip, resale) = (label(workspace_id, "Vip"), label(workspace_id, "Revenda"));
        let foreign = label(Uuid::now_v7(), "Vip");
        for (target, entity) in [
            (LabelTarget::Contact(Uuid::now_v7()), "contact"),
            (LabelTarget::Deal(Uuid::now_v7()), "deal"),
        ] {
            let repository = InMemoryLabelRepository::default()
                .with(&vip)
                .with(&resale)
                .with(&foreign)
                .with_target(workspace_id, target);
            let repository = Arc::new(repository);
            let use_case = AssignLabelsUseCase::new(repository.clone());
            let assign = async |who: &Actor, add: &[Uuid], remove: &[Uuid]| {
                let request = AssignLabelsRequest {
                    target,
                    add: add.to_vec(),
                    remove: remove.to_vec(),
                };
                use_case
                    .handle(who, request)
                    .await
                    .map(|response| response.data.iter().map(Label::id).collect::<Vec<_>>())
                    .map_err(|error| (error.status().as_u16(), error.body().error.field))
            };
            let writer = actor(workspace_id, &["customer:write"]);

            let added = assign(&writer, &[vip.id(), vip.id(), resale.id()], &[]).await;
            assert_eq!(added, Ok(vec![resale.id(), vip.id()]));
            let again = assign(&writer, &[vip.id()], &[]).await;
            assert_eq!(again, added);
            let left = assign(&writer, &[resale.id()], &[vip.id()]).await;
            assert_eq!(left, Ok(vec![resale.id()]));
            assert_eq!(assign(&writer, &[], &[vip.id()]).await, left);

            let on = |field: &str| Err((422, Some(field.to_string())));
            assert_eq!(assign(&writer, &[foreign.id()], &[]).await, on("add"));
            assert_eq!(assign(&writer, &[], &[foreign.id()]).await, on("remove"));
            let both = assign(&writer, &[vip.id()], &[vip.id()]).await;
            assert_eq!(both, on("remove"));
            let reader = actor(workspace_id, &["customer:read"]);
            let refused = assign(&reader, &[vip.id()], &[]).await;
            assert_eq!(refused, Err((403, None)));
            let stranger = actor(foreign.workspace_id(), &["customer:write"]);
            let missing = assign(&stranger, &[foreign.id()], &[]).await;
            assert_eq!(missing, Err((404, None)));

            let audits = repository.audits();
            assert_eq!(audits.len(), 2);
            assert_eq!(audits[1].payload["entity"], entity);
            assert_eq!(audits[1].payload["action"], "updated");
            assert_eq!(
                audits[1].payload["changes"],
                json!({ "labels_removed": [vip.id()] })
            );
        }
    }
}
