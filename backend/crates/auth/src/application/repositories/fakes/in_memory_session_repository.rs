use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{Rotation, SessionRepository};
use crate::enterprise::entities::{ActiveAccount, Member, RefreshTokenState, Session};

#[derive(Default)]
struct Stored {
    active: Vec<Session>,
    tokens: HashMap<String, (Uuid, Option<OffsetDateTime>)>,
    events: Vec<OutboxEvent>,
    members: Vec<Member>,
    workspaces: HashMap<Uuid, Uuid>,
}

#[derive(Default)]
pub struct InMemorySessionRepository {
    stored: Mutex<Stored>,
}

impl InMemorySessionRepository {
    pub fn active(&self) -> Vec<Session> {
        self.stored.lock().unwrap().active.clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.stored.lock().unwrap().events.clone()
    }

    pub fn join(&self, member: Member) {
        self.stored.lock().unwrap().members.push(member);
    }

    pub fn age_replaced_tokens(&self) {
        for (_, replaced_at) in self.stored.lock().unwrap().tokens.values_mut() {
            *replaced_at = replaced_at.map(|at| at - Session::CONCURRENT_REFRESH_WINDOW);
        }
    }
}

impl Stored {
    fn is_open(&self, user: &SignedInUser, now: OffsetDateTime) -> bool {
        self.active.iter().any(|session| {
            session.user_id() == user.user_id
                && session.id() == user.session_id
                && is_live(session, now)
        })
    }

    fn members_of(&self, user_id: Uuid) -> Vec<Member> {
        self.members
            .iter()
            .filter(|member| member.user_id() == user_id)
            .cloned()
            .collect()
    }
}

fn is_live(session: &Session, now: OffsetDateTime) -> bool {
    session.last_used_at() > Session::idle_cutoff(now)
}

#[async_trait]
impl SessionRepository for InMemorySessionRepository {
    async fn start(
        &self,
        session: &Session,
        refresh_token_hash: &str,
        _checked_password_hash: &str,
        event: Option<&OutboxEvent>,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        stored.active.push(session.clone());
        stored
            .tokens
            .insert(refresh_token_hash.to_string(), (session.id(), None));
        stored.events.extend(event.cloned());
        Ok(true)
    }

    async fn rotate(
        &self,
        presented_hash: &str,
        next_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Rotation, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let Some((id, replaced_at)) = stored.tokens.get(presented_hash).copied() else {
            return Ok(Rotation::Refused);
        };
        let Some(session) = stored
            .active
            .iter()
            .find(|session| session.id() == id && is_live(session, now))
            .cloned()
        else {
            return Ok(Rotation::Refused);
        };
        Ok(match Session::refresh_token_state(replaced_at, now) {
            RefreshTokenState::JustReplaced => Rotation::JustReplaced(session),
            RefreshTokenState::Reused => Rotation::Reused(session),
            RefreshTokenState::Current => {
                stored
                    .tokens
                    .insert(presented_hash.to_string(), (id, Some(now)));
                stored.tokens.insert(next_hash.to_string(), (id, None));
                Rotation::Rotated(session)
            }
        })
    }

    async fn find_by_refresh_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<SignedInUser>, UseCaseError> {
        let stored = self.stored.lock().unwrap();
        let id = stored.tokens.get(token_hash).map(|(id, _)| *id);
        Ok(stored
            .active
            .iter()
            .find(|session| Some(session.id()) == id)
            .map(|session| SignedInUser {
                user_id: session.user_id(),
                session_id: session.id(),
            }))
    }

    async fn active_account(
        &self,
        user: &SignedInUser,
        now: OffsetDateTime,
    ) -> Result<Option<ActiveAccount>, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        if !stored.is_open(user, now) {
            return Ok(None);
        }
        let recorded = stored.workspaces.get(&user.session_id).copied();
        let account = ActiveAccount::resolve(recorded, stored.members_of(user.user_id));
        if let ActiveAccount::Chosen(member) = &account {
            stored
                .workspaces
                .insert(user.session_id, member.workspace_id());
        }
        Ok(Some(account))
    }

    async fn switch_workspace(
        &self,
        user: &SignedInUser,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let allowed = stored.is_open(user, now)
            && stored
                .members_of(user.user_id)
                .iter()
                .any(|member| member.workspace_id() == workspace_id);
        if allowed {
            stored.workspaces.insert(user.session_id, workspace_id);
        }
        Ok(allowed)
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        _current_id: Uuid,
        _page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<Session>, u64), UseCaseError> {
        let mut sessions = self.active();
        sessions.retain(|session| session.user_id() == user_id && is_live(session, now));
        let total = sessions.len() as u64;
        Ok((sessions, total))
    }

    async fn end(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
        event: Option<&OutboxEvent>,
    ) -> Result<Option<Session>, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let position = stored.active.iter().position(|session| {
            session.user_id() == user_id && session.id() == id && is_live(session, now)
        });
        let ended = position.map(|position| stored.active.remove(position));
        if ended.is_some() {
            stored.events.extend(event.cloned());
        }
        Ok(ended)
    }

    async fn end_all(
        &self,
        user_id: Uuid,
        _now: OffsetDateTime,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        stored.active.retain(|session| session.user_id() != user_id);
        stored.events.extend(event.cloned());
        Ok(())
    }
}
