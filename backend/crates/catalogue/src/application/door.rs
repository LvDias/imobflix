use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ports::{Broker, BrokerDirectory, CatalogueReader};
use super::repositories::traits::{BlockRepository, ParticipantRepository};
use super::switches::CatalogueSwitches;

/// The text of the rules in force. A new one asks everybody again.
pub const RULES_VERSION: i16 = 1;

/// Look, filter and open (criterion 5).
pub const LOOK: &str = "property:read";
/// Offer, choose who sees, ask for an address, answer and end.
pub const ACT: &str = "workspace:write";

/// The same for every reason, so that nobody finds out which one it is.
pub fn not_found() -> UseCaseError {
    UseCaseError::NotFound("catalogue")
}

/// Who came in, and the ones who take part at this moment. It is never kept for another request.
pub struct Entered {
    pub reader: CatalogueReader,
    pub brokers: Vec<Broker>,
}

/// Criterion 1. Every answer about another account comes through here, at each request.
#[derive(Clone)]
pub struct CatalogueDoor {
    switches: Arc<CatalogueSwitches>,
    brokers: Arc<dyn BrokerDirectory>,
    blocks: Arc<dyn BlockRepository>,
    participants: Arc<dyn ParticipantRepository>,
}

impl CatalogueDoor {
    pub fn new(
        switches: Arc<CatalogueSwitches>,
        brokers: Arc<dyn BrokerDirectory>,
        blocks: Arc<dyn BlockRepository>,
        participants: Arc<dyn ParticipantRepository>,
    ) -> Self {
        Self {
            switches,
            brokers,
            blocks,
            participants,
        }
    }

    pub async fn taking_part(&self) -> Result<Vec<Broker>, UseCaseError> {
        let mut listed = self.switches.listed();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<_> = listed.iter().map(|account| account.workspace_id).collect();
        let blocked = self.blocks.blocked(&ids).await?;
        listed.retain(|account| !blocked.contains(&account.workspace_id));
        self.brokers.taking_part(&listed).await
    }

    /// Everything but the participation asks for the rules of now to be accepted (criterion 36), also by the captor of
    /// what is read. It ends no release: the routine of criterion 29 asks `taking_part`, which does not look at the rules.
    /// `permission` is asked only of who takes part: for the others, the catalogue does not exist.
    pub async fn enter(&self, actor: &Actor, permission: &str) -> Result<Entered, UseCaseError> {
        let entered = self.entered(actor.workspace_id()).await?;
        let entered = entered.ok_or_else(not_found)?;
        actor.require(permission)?;
        Ok(entered)
    }

    /// Without a person: for the copy of their own data, which shows no more than the screen.
    pub async fn entered(&self, workspace_id: Uuid) -> Result<Option<Entered>, UseCaseError> {
        let mut brokers = self.taking_part().await?;
        let ids: Vec<_> = brokers.iter().map(|broker| broker.workspace_id).collect();
        let accepted = self.participants.accepted(&ids, RULES_VERSION).await?;
        brokers.retain(|broker| accepted.contains(&broker.workspace_id));
        let captors: Vec<_> = brokers.iter().map(|broker| broker.workspace_id).collect();
        Ok(captors.contains(&workspace_id).then(|| Entered {
            reader: CatalogueReader::new(workspace_id, captors),
            brokers,
        }))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::application::fakes::InMemoryCatalogue;
    use crate::application::repositories::fakes::{
        InMemoryBlockRepository, InMemoryParticipantRepository,
    };
    use crate::application::repositories::traits::Participant;
    use crate::application::switches::Creci;

    struct Scene {
        ana: Uuid,
        bruno: Uuid,
        switches: CatalogueSwitches,
        catalogue: Arc<InMemoryCatalogue>,
        blocks: Arc<InMemoryBlockRepository>,
        participants: Arc<InMemoryParticipantRepository>,
    }

    impl Scene {
        fn new() -> Self {
            let [ana, bruno] = [Uuid::now_v7(), Uuid::now_v7()];
            let listed = [(ana, "GO-00001"), (bruno, "GO-11111")];
            let accounts = listed.map(|(id, creci)| (id, Creci::parse(creci).unwrap()));
            let scene = Self {
                ana,
                bruno,
                switches: CatalogueSwitches {
                    is_enabled: true,
                    accounts: accounts.clone().into(),
                    ..CatalogueSwitches::default()
                },
                catalogue: Arc::default(),
                blocks: Arc::default(),
                participants: Arc::default(),
            };
            for (workspace_id, creci) in accounts {
                scene.catalogue.brokers.lock().unwrap().push(Broker {
                    workspace_id,
                    professional_name: "Pessoa Inventada".into(),
                    creci,
                    is_company: false,
                    cities: Vec::new(),
                });
                let participant = Participant {
                    workspace_id,
                    partner_whatsapp: "+5562900000001".into(),
                    rules_version: RULES_VERSION,
                    version: 1,
                };
                scene
                    .participants
                    .participants
                    .lock()
                    .unwrap()
                    .push(participant);
            }
            scene
        }

        /// To act, with only this permission.
        async fn enter_to(
            &self,
            workspace_id: Uuid,
            permission: &str,
        ) -> Result<Entered, UseCaseError> {
            let door = CatalogueDoor::new(
                Arc::new(self.switches.clone()),
                self.catalogue.clone(),
                self.blocks.clone(),
                self.participants.clone(),
            );
            let granted = vec![permission.to_string()];
            let actor = Actor::new(Uuid::now_v7(), workspace_id, granted, Channel::Web);
            door.enter(&actor, ACT).await
        }

        async fn enter(&self, workspace_id: Uuid) -> Option<Vec<Uuid>> {
            match self.enter_to(workspace_id, ACT).await {
                Ok(entered) => {
                    assert_eq!(entered.reader.workspace_id(), workspace_id);
                    Some(entered.reader.captors().to_vec())
                }
                Err(UseCaseError::NotFound(_)) => None,
                Err(error) => panic!("{error}"),
            }
        }
    }

    #[tokio::test]
    async fn only_who_takes_part_now_and_accepted_the_rules_comes_in() {
        let mut scene = Scene::new();
        let (ana, bruno) = (scene.ana, scene.bruno);
        let mut both = vec![ana, bruno];
        both.sort_unstable();
        let mut captors = scene.enter(ana).await.unwrap();
        captors.sort_unstable();
        assert_eq!(captors, both);
        assert_eq!(scene.enter(Uuid::now_v7()).await, None);

        scene.participants.participants.lock().unwrap()[0].rules_version = RULES_VERSION - 1;
        assert_eq!(scene.enter(ana).await, None);
        assert_eq!(scene.enter(bruno).await, Some(vec![bruno]));
        scene.participants.participants.lock().unwrap()[0].rules_version = RULES_VERSION;

        scene.switches.is_enabled = false;
        assert_eq!(scene.enter(ana).await, None);
        scene.switches.is_enabled = true;

        // Another CRECI in the profile is not the one that our team looked at.
        scene
            .switches
            .accounts
            .insert(bruno, Creci::parse("GO-22222").unwrap());
        assert_eq!(scene.enter(bruno).await, None);
        assert_eq!(scene.enter(ana).await, Some(vec![ana]));
    }

    #[tokio::test]
    async fn who_may_only_look_does_not_act_and_outside_it_does_not_exist() {
        let scene = Scene::new();
        let refused = scene.enter_to(scene.ana, LOOK).await.err();
        assert!(matches!(refused, Some(UseCaseError::Forbidden)));
        let outside = scene.enter_to(Uuid::now_v7(), LOOK).await.err();
        assert!(matches!(outside, Some(UseCaseError::NotFound(_))));
    }

    #[tokio::test]
    async fn a_blocked_account_neither_comes_in_nor_is_read() {
        let scene = Scene::new();
        scene.blocks.blocked.lock().unwrap().insert(scene.bruno);
        assert_eq!(scene.enter(scene.bruno).await, None);
        assert_eq!(scene.enter(scene.ana).await, Some(vec![scene.ana]));
        scene.blocks.blocked.lock().unwrap().clear();
        assert!(scene.enter(scene.bruno).await.is_some());
    }
}
