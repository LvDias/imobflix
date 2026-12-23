use shared_kernel::{Actor, Channel, InMemoryStorage, SignedInUser};
use uuid::Uuid;

use super::*;
use crate::application::repositories::fakes::InMemoryProfileRepository;
use crate::enterprise::entities::{PersonEventKind, Registration};
use crate::enterprise::value_objects::{Document, DocumentType};

pub const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];

pub struct Fixture {
    pub actor: Actor,
    pub signed_in: SignedInUser,
    pub repository: Arc<InMemoryProfileRepository>,
    pub storage: Arc<InMemoryStorage>,
}

pub fn fixture() -> Fixture {
    let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Web);
    let registration = Registration {
        name: "Ana Inventada".into(),
        holder_document: Some(Document::parse(DocumentType::Cpf, "52998224725").unwrap()),
    };
    Fixture {
        repository: Arc::new(InMemoryProfileRepository::with_user(
            actor.user_id(),
            registration,
        )),
        storage: Arc::new(InMemoryStorage::default()),
        signed_in: SignedInUser {
            user_id: actor.user_id(),
            session_id: Uuid::now_v7(),
        },
        actor,
    }
}

impl Fixture {
    pub async fn profile(&self) -> Profile {
        self.repository
            .find_by_user_id(self.actor.user_id())
            .await
            .unwrap()
            .unwrap()
    }

    pub fn events(&self) -> Vec<PersonEventKind> {
        let events = self.repository.events.lock().unwrap();
        events.iter().map(|event| event.kind).collect()
    }
}

pub fn stranger() -> Actor {
    Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Web)
}
