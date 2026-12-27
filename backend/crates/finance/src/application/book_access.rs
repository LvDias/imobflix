use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use super::ports::{FinanceMember, FinanceMembers, PersonalBooksInChat};
use super::repositories::traits::{BookRepository, BookViewer};
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::BookKind;

pub const ACCESS_PERMISSION: &str = "finance:access";
pub const MANAGE_PERMISSION: &str = "finance:manage";

#[derive(Clone)]
pub struct BookAccess {
    book_repository: Arc<dyn BookRepository>,
    members: Arc<dyn FinanceMembers>,
    personal_in_chat: Option<Arc<dyn PersonalBooksInChat>>,
}

impl BookAccess {
    pub fn new(book_repository: Arc<dyn BookRepository>, members: Arc<dyn FinanceMembers>) -> Self {
        Self {
            book_repository,
            members,
            personal_in_chat: None,
        }
    }

    pub fn with_personal_in_chat(self, choice: Option<Arc<dyn PersonalBooksInChat>>) -> Self {
        Self {
            personal_in_chat: choice,
            ..self
        }
    }

    pub async fn open(&self, actor: &Actor, book_id: Uuid) -> Result<Book, UseCaseError> {
        let viewer = self.viewer(actor).await?;
        let book = self
            .book_repository
            .find(actor.workspace_id(), viewer, book_id)
            .await?
            .ok_or(UseCaseError::NotFound("book"))?;
        if book.kind() == BookKind::Personal && !self.shows_personal(actor).await? {
            return Err(UseCaseError::NotFound("book"));
        }
        Ok(book)
    }

    pub async fn list(&self, actor: &Actor) -> Result<Vec<Book>, UseCaseError> {
        let viewer = self.viewer(actor).await?;
        let mut books = self
            .book_repository
            .list(actor.workspace_id(), viewer)
            .await?;
        if !self.shows_personal(actor).await? {
            books.retain(|book| book.kind() != BookKind::Personal);
        }
        Ok(books)
    }

    /// The books where a commission or the fee of a rental enters. Who manages the books also sees what waits
    /// before there is one.
    pub async fn list_business(&self, actor: &Actor) -> Result<Vec<Book>, UseCaseError> {
        let mut books = self.list(actor).await?;
        books.retain(|book| book.kind() == BookKind::Business);
        if books.is_empty() {
            actor.require(MANAGE_PERMISSION)?;
        }
        Ok(books)
    }

    /// Whether the chat may read the personal books in the conversations of this person.
    pub(crate) async fn is_personal_on_in_chat(&self, actor: &Actor) -> Result<bool, UseCaseError> {
        match &self.personal_in_chat {
            Some(choice) => choice.is_on(actor.workspace_id(), actor.user_id()).await,
            None => Ok(false),
        }
    }

    async fn shows_personal(&self, actor: &Actor) -> Result<bool, UseCaseError> {
        Ok(actor.channel() != Channel::Assistant || self.is_personal_on_in_chat(actor).await?)
    }

    /// The books whose side of a transfer may tell about the other side, read from `book_id`.
    /// The chat keeps what it read after the access to the other book ends, so there it is only
    /// the book that was asked for.
    pub async fn transfer_sides(
        &self,
        actor: &Actor,
        book_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        if actor.channel() == Channel::Assistant {
            return Ok(vec![book_id]);
        }
        let books = self.list(actor).await?;
        Ok(books.iter().map(|book| book.id()).collect())
    }

    pub async fn list_for_member(
        &self,
        workspace_id: Uuid,
        member: &FinanceMember,
    ) -> Result<Vec<Book>, UseCaseError> {
        self.book_repository
            .list(workspace_id, viewer_of(member))
            .await
    }

    pub(crate) async fn viewer(&self, actor: &Actor) -> Result<BookViewer, UseCaseError> {
        actor.require(ACCESS_PERMISSION)?;
        if actor.require(MANAGE_PERMISSION).is_ok() {
            return Ok(BookViewer::Owner);
        }
        self.members
            .list(actor.workspace_id())
            .await?
            .iter()
            .find(|member| member.user_id == actor.user_id())
            .map(viewer_of)
            .ok_or(UseCaseError::Forbidden)
    }
}

fn viewer_of(member: &FinanceMember) -> BookViewer {
    if member.is_owner {
        BookViewer::Owner
    } else {
        BookViewer::Member(member.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::application::repositories::fakes::InMemoryBookRepository;
    use crate::test_support::{actor, member, owner};

    struct Scene {
        access: BookAccess,
        books: Arc<InMemoryBookRepository>,
        members: Arc<InMemoryFinanceMembers>,
        workspace_id: Uuid,
        company: Book,
        personal: Book,
    }

    fn scene() -> Scene {
        let workspace_id = Uuid::now_v7();
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        let company = Book::new(workspace_id, "Empresa", BookKind::Business).unwrap();
        let personal = Book::new(workspace_id, "Pessoal", BookKind::Personal).unwrap();
        books.insert(company.clone());
        books.insert(personal.clone());
        Scene {
            access: BookAccess::new(books.clone(), members.clone()),
            books,
            members,
            workspace_id,
            company,
            personal,
        }
    }

    #[tokio::test]
    async fn without_finance_access_everything_is_forbidden() {
        let scene = scene();
        for permissions in [vec![], vec!["audit:read"], vec![MANAGE_PERMISSION]] {
            let actor = actor(scene.workspace_id, &permissions);
            let opened = scene.access.open(&actor, scene.company.id()).await;
            assert!(matches!(opened, Err(UseCaseError::Forbidden)));
            let listed = scene.access.list(&actor).await;
            assert!(matches!(listed, Err(UseCaseError::Forbidden)));
        }
    }

    #[tokio::test]
    async fn the_owner_opens_every_book_of_the_own_workspace_only() {
        let scene = scene();
        let ana = owner(scene.workspace_id);
        assert_eq!(scene.access.list(&ana).await.unwrap().len(), 2);
        assert!(scene.access.open(&ana, scene.personal.id()).await.is_ok());

        let stranger = owner(Uuid::now_v7());
        assert_eq!(scene.access.list(&stranger).await.unwrap(), vec![]);
        let refused = scene.access.open(&stranger, scene.company.id()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
    }

    #[tokio::test]
    async fn a_member_opens_only_the_granted_book_and_starts_with_none_when_invited_again() {
        let scene = scene();
        let bia = actor(scene.workspace_id, &[ACCESS_PERMISSION]);
        let first = member(bia.user_id());
        scene.members.set(scene.workspace_id, vec![first.clone()]);
        assert_eq!(scene.access.list(&bia).await.unwrap(), vec![]);

        scene.books.grant(scene.company.id(), first.id);
        assert_eq!(
            scene.access.list(&bia).await.unwrap(),
            vec![scene.company.clone()]
        );
        assert_eq!(
            scene.access.open(&bia, scene.company.id()).await.unwrap(),
            scene.company
        );
        let refused = scene.access.open(&bia, scene.personal.id()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));

        let again = member(bia.user_id());
        scene.members.set(scene.workspace_id, vec![again]);
        assert_eq!(scene.access.list(&bia).await.unwrap(), vec![]);
        let refused = scene.access.open(&bia, scene.company.id()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
    }

    #[tokio::test]
    async fn in_the_chat_a_personal_book_does_not_exist_not_even_for_the_owner() {
        let scene = scene();
        let mut owner = member(Uuid::now_v7());
        owner.is_owner = true;
        let granted = member(Uuid::now_v7());
        scene.books.grant(scene.company.id(), granted.id);
        scene.books.grant(scene.personal.id(), granted.id);
        let people = vec![owner, granted];
        scene.members.set(scene.workspace_id, people.clone());
        for person in people {
            let through = |channel| {
                let permissions = vec![ACCESS_PERMISSION.into(), MANAGE_PERMISSION.into()];
                Actor::new(person.user_id, scene.workspace_id, permissions, channel)
            };
            let chat = through(Channel::Assistant);
            assert_eq!(
                scene.access.list(&chat).await.unwrap(),
                std::slice::from_ref(&scene.company)
            );
            assert!(scene.access.open(&chat, scene.company.id()).await.is_ok());
            let refused = scene.access.open(&chat, scene.personal.id()).await;
            assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
            let web = through(Channel::Web);
            assert_eq!(scene.access.list(&web).await.unwrap().len(), 2);
        }
    }

    struct OnFor(Uuid);

    #[async_trait::async_trait]
    impl PersonalBooksInChat for OnFor {
        async fn is_on(&self, _: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
            Ok(user_id == self.0)
        }
    }

    #[tokio::test]
    async fn turned_on_the_personal_book_enters_only_the_chat_of_who_turned_it_on() {
        let scene = scene();
        let mut owner = member(Uuid::now_v7());
        owner.is_owner = true;
        let granted = member(Uuid::now_v7());
        scene.books.grant(scene.personal.id(), granted.id);
        let access = scene.access.clone();
        let access = access.with_personal_in_chat(Some(Arc::new(OnFor(owner.user_id))));
        let people = [(owner.user_id, 2, true), (granted.user_id, 0, false)];
        scene.members.set(scene.workspace_id, vec![owner, granted]);
        for (user_id, listed, opens) in people {
            let permissions = vec![ACCESS_PERMISSION.into()];
            let chat = Actor::new(user_id, scene.workspace_id, permissions, Channel::Assistant);
            assert_eq!(access.list(&chat).await.unwrap().len(), listed);
            assert_eq!(access.open(&chat, scene.personal.id()).await.is_ok(), opens);
            let company = scene.company.id();
            let sides = access.transfer_sides(&chat, company).await.unwrap();
            assert_eq!(sides, [company]);
        }
    }

    #[tokio::test]
    async fn an_actor_who_is_no_longer_a_member_is_forbidden() {
        let scene = scene();
        let gone = actor(scene.workspace_id, &[ACCESS_PERMISSION]);
        let refused = scene.access.list(&gone).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }

    #[tokio::test]
    async fn a_job_without_an_actor_sees_what_the_member_sees() {
        let scene = scene();
        let mut person = member(Uuid::now_v7());
        scene.books.grant(scene.personal.id(), person.id);
        let books = scene
            .access
            .list_for_member(scene.workspace_id, &person)
            .await
            .unwrap();
        assert_eq!(books, vec![scene.personal.clone()]);
        person.is_owner = true;
        let books = scene
            .access
            .list_for_member(scene.workspace_id, &person)
            .await
            .unwrap();
        assert_eq!(books.len(), 2);
    }
}
