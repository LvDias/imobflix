use std::collections::BTreeMap;
use std::sync::Arc;

use shared_kernel::{Actor, Channel, PageRequest, clock};
use uuid::Uuid;

use super::erase::{EraseConversationRequest, EraseConversationUseCase};
use super::get::{GetConversationRequest, GetConversationUseCase};
use super::list::{ListConversationsRequest, ListConversationsUseCase};
use crate::application::consultation::Consultation;
use crate::application::members::{AssistantMember, FixedMembers};
use crate::application::records::FixedRecords;
use crate::application::repositories::fakes::InMemoryConversationRepository;
use crate::application::repositories::traits::{ConversationRepository, Writer};
use crate::context::{AssistantConfig, Workspaces};
use crate::enterprise::entities::ConversationStatus::{Anonymized, Open, Unavailable};
use crate::enterprise::entities::{Author, LinkedRecord, Message, RecordKind};

#[tokio::test]
async fn each_person_reads_and_erases_only_their_own_and_a_lost_one_comes_without_texts() {
    let workspace_id = Uuid::now_v7();
    let members = [true, false].map(|is_owner| AssistantMember {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        name: "Pessoa Inventada".into(),
        is_owner,
    });
    let actor = |user_id, channel| Actor::new(user_id, workspace_id, vec![], channel);
    let [owner, broker] = members
        .each_ref()
        .map(|member| actor(member.user_id, Channel::Web));
    let chat = actor(members[1].user_id, Channel::Assistant);
    let stranger = actor(Uuid::now_v7(), Channel::Web);
    let writer = Writer {
        workspace_id,
        member_id: members[1].id,
    };
    let repository = Arc::new(InMemoryConversationRepository::default());
    let statuses = [Open, Anonymized, Unavailable];
    let mut answers = BTreeMap::new();
    let mut ids = Vec::new();
    for status in statuses {
        let question = Message {
            id: Uuid::now_v7(),
            author: Author::Person,
            body: "Pergunta inventada".into(),
            created_at: clock::now(),
        };
        let id = repository.start(writer, &question).await.unwrap();
        let record = LinkedRecord {
            kind: RecordKind::Contact,
            id: Uuid::now_v7(),
            read_at: clock::now(),
        };
        let consultation = Consultation {
            tool: "read_contact",
            is_finance: false,
            result: "read",
            records: &[record],
        };
        let event = consultation.into_event(&chat).unwrap();
        let linked = repository.link(writer, id, &[record], &event).await;
        linked.unwrap();
        answers.insert(record.id, status);
        ids.push(id);
    }
    let records = Arc::new(FixedRecords(answers));
    let members = Arc::new(FixedMembers(members.to_vec()));
    let listed = Workspaces::Only(vec![workspace_id]);
    let on = Some(AssistantConfig { workspaces: listed });

    for (config, who, refused) in [
        (&on, &owner, 404),
        (&on, &chat, 403),
        (&on, &stranger, 403),
        (&None, &broker, 404),
        (&on, &broker, 0),
    ] {
        let list = ListConversationsUseCase::new(
            config.clone(),
            members.clone(),
            records.clone(),
            repository.clone(),
        );
        let get = GetConversationUseCase::new(
            config.clone(),
            members.clone(),
            records.clone(),
            repository.clone(),
        );
        let erase =
            EraseConversationUseCase::new(config.clone(), members.clone(), repository.clone());
        let page = PageRequest::new(None, None).unwrap();
        let shown = list.handle(who, ListConversationsRequest { page }).await;
        let shown = shown.map(|shown| (shown.data, shown.meta.total));
        if refused == 0 {
            let (shown, total) = shown.unwrap();
            let shown: Vec<_> = shown.iter().map(|(_, status)| *status).collect();
            assert_eq!((shown.as_slice(), total), (statuses.as_slice(), 3));
        } else if who.user_id() == owner.user_id() {
            assert_eq!(shown.unwrap(), (Vec::new(), 0));
        } else {
            assert_eq!(shown.err().unwrap().status(), refused);
        }
        for (id, status) in ids.iter().zip(statuses) {
            let read = get.handle(who, GetConversationRequest { id: *id }).await;
            let erased = async || {
                erase
                    .handle(who, EraseConversationRequest { id: *id })
                    .await
            };
            if refused != 0 {
                assert_eq!(read.err().unwrap().status(), refused);
                assert_eq!(erased().await.err().unwrap().status(), refused);
                continue;
            }
            let read = read.unwrap();
            let texts = usize::from(status != Unavailable);
            assert_eq!((read.status, read.messages.len()), (status, texts));
            erased().await.unwrap();
            assert_eq!(erased().await.err().unwrap().status(), 404);
        }
    }
}
