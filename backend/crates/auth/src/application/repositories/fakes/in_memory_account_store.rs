use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    Acceptance, AcceptedRule, AgencyRuleRepository, InvitationRepository, MemberProfile,
    MemberRepository, Membership, MembershipRepository, RuleRecording, UserRepository,
    WorkspaceInsertion, WorkspaceRepository,
};
use crate::application::usecases::invitation::cancellation;
use crate::enterprise::entities::{Invitation, Member, RuleAcceptance, User, Workspace};
use crate::enterprise::value_objects::{
    AccountLimits, Document, Email, HoldDays, OwnedAccount, Role, WorkspaceKind,
};

#[derive(Default)]
pub struct AccountState {
    pub users: Vec<User>,
    pub workspaces: Vec<Workspace>,
    pub members: Vec<Member>,
    pub invitations: Vec<Invitation>,
    pub accepted: Vec<Invitation>,
    pub acceptances: Vec<RuleAcceptance>,
    pub events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryAccountStore {
    state: Mutex<AccountState>,
}

impl InMemoryAccountStore {
    pub fn state(&self) -> MutexGuard<'_, AccountState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl AccountState {
    fn profile(&self, member: &Member) -> Option<MemberProfile> {
        let user = self
            .users
            .iter()
            .find(|user| user.id() == member.user_id())?;
        Some(MemberProfile {
            member: member.clone(),
            name: user.name().to_string(),
            email: user.email().clone(),
            is_person_removed: false,
        })
    }

    fn profiles(&self, workspace_id: Uuid) -> Vec<MemberProfile> {
        self.members
            .iter()
            .filter(|member| member.workspace_id() == workspace_id)
            .filter_map(|member| self.profile(member))
            .collect()
    }

    fn owned_by(&self, user_id: Uuid) -> Vec<Workspace> {
        self.members
            .iter()
            .filter(|member| member.user_id() == user_id && member.role() == Role::Owner)
            .filter_map(|member| {
                self.workspaces
                    .iter()
                    .find(|workspace| workspace.id() == member.workspace_id())
            })
            .cloned()
            .collect()
    }

    fn hold_days(&self, workspace_id: Uuid) -> Option<HoldDays> {
        self.workspaces
            .iter()
            .find(|workspace| workspace.id() == workspace_id)
            .and_then(Workspace::hold_days)
    }

    fn latest_acceptance(&self, member_id: Uuid) -> Option<&RuleAcceptance> {
        self.acceptances
            .iter()
            .rfind(|acceptance| acceptance.member_id == member_id)
    }

    fn cancel_invitations_of(
        &mut self,
        member: &Member,
        actor: &Actor,
    ) -> Result<(), UseCaseError> {
        let (cancelled, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.invitations)
            .into_iter()
            .partition(|invitation| {
                invitation.workspace_id() == member.workspace_id()
                    && invitation.invited_by() == member.user_id()
            });
        self.invitations = kept;
        for invitation in &cancelled {
            self.events.push(cancellation(actor, invitation)?);
        }
        Ok(())
    }

    fn take_invitation(&mut self, invitation: &Invitation) -> bool {
        let pending = self.invitations.len();
        self.invitations.retain(|other| other != invitation);
        self.invitations.len() < pending
    }
}

fn paginate<T>(items: Vec<T>, page: PageRequest) -> (Vec<T>, u64) {
    let total = items.len() as u64;
    let offset = usize::try_from(page.offset()).unwrap_or_default();
    let items = items
        .into_iter()
        .skip(offset)
        .take(page.per_page as usize)
        .collect();
    (items, total)
}

#[async_trait]
impl UserRepository for InMemoryAccountStore {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, UseCaseError> {
        let state = self.state();
        Ok(state.users.iter().find(|user| user.id() == id).cloned())
    }

    async fn find_by_verified_email(&self, email: &Email) -> Result<Option<User>, UseCaseError> {
        let state = self.state();
        Ok(state
            .users
            .iter()
            .find(|user| {
                user.is_email_verified() && user.email().normalized() == email.normalized()
            })
            .cloned())
    }
}

#[async_trait]
impl MembershipRepository for InMemoryAccountStore {
    async fn list(&self, user_id: Uuid) -> Result<Vec<Membership>, UseCaseError> {
        let state = self.state();
        Ok(state
            .members
            .iter()
            .filter(|member| member.user_id() == user_id)
            .map(|member| {
                let workspace = state
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.id() == member.workspace_id());
                Membership {
                    member: member.clone(),
                    workspace_name: workspace
                        .map(|workspace| workspace.name().to_string())
                        .unwrap_or_default(),
                    workspace_kind: workspace
                        .map_or(WorkspaceKind::Individual, |workspace| workspace.kind()),
                    is_suspended: false,
                }
            })
            .collect())
    }
}

#[async_trait]
impl WorkspaceRepository for InMemoryAccountStore {
    async fn insert(
        &self,
        workspace: &Workspace,
        owner: &Member,
        _session_id: Uuid,
        events: &[OutboxEvent],
        limits: &AccountLimits,
    ) -> Result<WorkspaceInsertion, UseCaseError> {
        let owned = self.list_owned(owner.user_id()).await?;
        limits.admit(workspace.kind(), &owned, workspace.created_at())?;
        let mut state = self.state();
        if state
            .workspaces
            .iter()
            .any(|other| other.holder_document() == workspace.holder_document())
        {
            return Ok(WorkspaceInsertion::DocumentTaken);
        }
        state.workspaces.push(workspace.clone());
        state.members.push(owner.clone());
        state.events.extend_from_slice(events);
        Ok(WorkspaceInsertion::Inserted)
    }

    async fn find_owned(
        &self,
        user_id: Uuid,
        kind: WorkspaceKind,
        document: &Document,
    ) -> Result<Option<Workspace>, UseCaseError> {
        Ok(self
            .state()
            .owned_by(user_id)
            .into_iter()
            .find(|owned| owned.kind() == kind && owned.holder_document() == document))
    }

    async fn list_owned(&self, user_id: Uuid) -> Result<Vec<OwnedAccount>, UseCaseError> {
        let owned = self.state().owned_by(user_id);
        Ok(owned
            .iter()
            .map(|workspace| OwnedAccount {
                kind: workspace.kind(),
                created_at: workspace.created_at(),
                is_active: true,
                is_suspended: false,
            })
            .collect())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError> {
        let state = self.state();
        Ok(state
            .workspaces
            .iter()
            .find(|workspace| workspace.id() == id)
            .cloned())
    }
}

#[async_trait]
impl MemberRepository for InMemoryAccountStore {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberProfile>, UseCaseError> {
        let profiles = self.state().profiles(workspace_id);
        Ok(profiles
            .into_iter()
            .find(|profile| profile.member.id() == id))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<MemberProfile>, u64), UseCaseError> {
        Ok(paginate(self.state().profiles(workspace_id), page))
    }

    async fn has_email(&self, workspace_id: Uuid, email: &Email) -> Result<bool, UseCaseError> {
        let profiles = self.state().profiles(workspace_id);
        Ok(profiles
            .iter()
            .any(|profile| profile.email.normalized() == email.normalized()))
    }

    async fn update(
        &self,
        before: &Member,
        after: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let Some(stored) = state.members.iter_mut().find(|member| *member == before) else {
            return Ok(false);
        };
        *stored = after.clone();
        state.events.push(event.clone());
        if !after.role().can_invite() {
            state.cancel_invitations_of(after, actor)?;
        }
        Ok(true)
    }

    async fn remove(
        &self,
        member: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let Some(position) = state.members.iter().position(|other| other == member) else {
            return Ok(false);
        };
        state.members.remove(position);
        state.events.push(event.clone());
        state.cancel_invitations_of(member, actor)?;
        Ok(true)
    }
}

#[async_trait]
impl InvitationRepository for InMemoryAccountStore {
    async fn insert(
        &self,
        invitation: &Invitation,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let pending = state.invitations.iter().any(|other| {
            other.workspace_id() == invitation.workspace_id()
                && other.email().normalized() == invitation.email().normalized()
        });
        if !pending {
            state.invitations.push(invitation.clone());
            state.events.push(event.clone());
        }
        Ok(!pending)
    }

    async fn find_pending(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError> {
        Ok(self
            .find_pending_in_any_workspace(id)
            .await?
            .filter(|invitation| invitation.workspace_id() == workspace_id))
    }

    async fn find_pending_in_any_workspace(
        &self,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError> {
        let state = self.state();
        Ok(state
            .invitations
            .iter()
            .find(|invitation| invitation.id() == id)
            .cloned())
    }

    async fn find_accepted(&self, id: Uuid) -> Result<Option<Invitation>, UseCaseError> {
        let state = self.state();
        Ok(state
            .accepted
            .iter()
            .find(|invitation| invitation.id() == id)
            .cloned())
    }

    async fn list_pending(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<Invitation>, u64), UseCaseError> {
        let invitations = self
            .state()
            .invitations
            .iter()
            .filter(|invitation| invitation.workspace_id() == workspace_id)
            .cloned()
            .collect();
        Ok(paginate(invitations, page))
    }

    async fn renew(
        &self,
        before: &Invitation,
        after: &Invitation,
        _author: Uuid,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let taken = state.take_invitation(before);
        if taken {
            state.invitations.push(after.clone());
            state.events.push(event.clone());
        }
        Ok(taken)
    }

    async fn remove(
        &self,
        invitation: &Invitation,
        _author: Uuid,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let taken = state.take_invitation(invitation);
        if taken {
            state.events.push(event.clone());
        }
        Ok(taken)
    }

    async fn accept(
        &self,
        invitation: &Invitation,
        member: &Member,
        rule: Option<&RuleAcceptance>,
        _session_id: Uuid,
        now: OffsetDateTime,
        event: &OutboxEvent,
    ) -> Result<Acceptance, UseCaseError> {
        let mut state = self.state();
        let is_member = state.members.iter().any(|other| {
            other.user_id() == member.user_id() && other.workspace_id() == member.workspace_id()
        });
        if is_member {
            return Ok(Acceptance::AlreadyMember);
        }
        if rule.is_some_and(|rule| state.hold_days(rule.workspace_id) != Some(rule.hold_days)) {
            return Ok(Acceptance::RuleChanged);
        }
        if invitation.is_expired(now) || !state.take_invitation(invitation) {
            return Ok(Acceptance::NoLongerValid);
        }
        state.accepted.push(invitation.clone());
        state.acceptances.extend(rule.cloned());
        state.members.push(member.clone());
        state.events.push(event.clone());
        Ok(Acceptance::Accepted)
    }
}

#[async_trait]
impl AgencyRuleRepository for InMemoryAccountStore {
    async fn update_hold_days(
        &self,
        workspace_id: Uuid,
        before: Option<HoldDays>,
        after: HoldDays,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut state = self.state();
        let Some(workspace) = state
            .workspaces
            .iter_mut()
            .find(|workspace| workspace.id() == workspace_id && workspace.hold_days() == before)
        else {
            return Ok(false);
        };
        *workspace = Workspace::restore(
            workspace.id(),
            workspace.name().to_string(),
            workspace.kind(),
            workspace.holder_document().clone(),
            Some(after),
            workspace.created_at(),
        );
        state.events.push(event.clone());
        Ok(true)
    }

    async fn find_latest(
        &self,
        _workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<RuleAcceptance>, UseCaseError> {
        Ok(self.state().latest_acceptance(member_id).cloned())
    }

    async fn record(
        &self,
        acceptance: &RuleAcceptance,
        previous: Option<Uuid>,
        event: &OutboxEvent,
    ) -> Result<RuleRecording, UseCaseError> {
        let mut state = self.state();
        let latest = state.latest_acceptance(acceptance.member_id);
        if latest.map(|latest| latest.id) != previous {
            return Ok(RuleRecording::AcceptedMeanwhile);
        }
        if state.hold_days(acceptance.workspace_id) != Some(acceptance.hold_days) {
            return Ok(RuleRecording::RuleChanged);
        }
        state.acceptances.push(acceptance.clone());
        state.events.push(event.clone());
        Ok(RuleRecording::Recorded)
    }

    async fn list_of_person(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AcceptedRule>, u64), UseCaseError> {
        let state = self.state();
        let accepted = state
            .acceptances
            .iter()
            .rev()
            .filter(|acceptance| {
                state
                    .members
                    .iter()
                    .any(|m| m.id() == acceptance.member_id && m.user_id() == user_id)
            })
            .map(|acceptance| AcceptedRule {
                workspace_name: state
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.id() == acceptance.workspace_id)
                    .map(|workspace| workspace.name().to_string())
                    .unwrap_or_default(),
                acceptance: acceptance.clone(),
            })
            .collect();
        Ok(paginate(accepted, page))
    }
}
