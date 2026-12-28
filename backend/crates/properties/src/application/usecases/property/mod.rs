pub mod arrival;
pub mod change_captor;
pub mod changes;
pub mod get;
pub mod get_overview;
pub mod list;
pub mod list_captors;
pub mod list_history;
pub mod list_matches;
pub mod list_places;
pub mod list_price_changes;
pub mod list_removed;
pub mod numbers;
pub mod register;
pub mod remove;
pub mod restore;
pub mod search;
pub mod set_status;
pub mod update;

#[cfg(test)]
pub mod scene;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{AddressMatch, PropertyRepository, StoredProperty};
use crate::application::scope::{Access, Scope, Writer};
use crate::application::usecases::owner::READ_CUSTOMERS;
use crate::enterprise::entities::{Property, PropertyRecord};
use crate::enterprise::value_objects::BelongsTo;

pub const READ: &str = "property:read";
pub const WRITE: &str = "property:write";
pub const MANAGE: &str = "property:manage";
/// The site of the broker and what is on it, and the logo on the photos of the account.
pub const MANAGE_SITE: &str = "workspace:write";
pub const READ_DOCUMENTS: &str = "customer:document";
const READ_ALL_CUSTOMERS: &str = "customer:read_all";

/// What is as sensitive as the documents of a customer: registry number, files and authorization.
pub fn require_documents(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require(READ)?;
    actor.require(READ_DOCUMENTS)?;
    match actor.channel() {
        Channel::Web => Ok(()),
        _ => Err(UseCaseError::Forbidden),
    }
}

#[derive(Debug, Clone)]
pub struct PropertyDetails {
    pub stored: StoredProperty,
    pub can_manage: bool,
    pub shows_private_notes: bool,
    pub listing: Option<ListingDetails>,
    /// Only of a property that is on the site of the broker.
    pub site: Option<SiteDetails>,
    /// Only when it is read by who is told, and never in the answer to who saved it.
    pub repeated: Option<Vec<AddressMatch>>,
    /// The referrals are on, and the person may read who referred.
    pub has_referrals: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteDetails {
    pub is_checked: bool,
    pub can_check: bool,
    /// By name, who may check it.
    pub checkers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingDetails {
    pub belongs_to: BelongsTo,
    pub captor: Option<String>,
    /// The captor, when they do not see every deal of the agency: they follow the linked ones that they do not
    /// attend.
    pub following_captor_id: Option<Uuid>,
    pub is_captor: bool,
    /// Whether the whole record opens, and not only the overview.
    pub sees_everything: bool,
    pub can_edit: bool,
    pub can_change_captor: bool,
}

/// A line of a list.
#[derive(Debug, Clone)]
pub struct ListedProperty {
    pub stored: StoredProperty,
    pub listing: Option<ListingDetails>,
    /// `None` for who is not told.
    pub may_be_repeated: Option<bool>,
    /// It arrived from an agency, and nobody marked it as seen.
    pub is_new_arrival: bool,
}

#[derive(Clone)]
pub struct PropertyDesk {
    pub property_repository: Arc<dyn PropertyRepository>,
    member_directory: Arc<dyn MemberDirectory>,
    referrals_enabled: bool,
}

impl PropertyDesk {
    pub fn new(
        property_repository: Arc<dyn PropertyRepository>,
        member_directory: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            property_repository,
            member_directory,
            referrals_enabled: false,
        }
    }

    pub fn with_referrals(self, referrals_enabled: bool) -> Self {
        Self {
            referrals_enabled,
            ..self
        }
    }

    /// Only for who sees everything of it: whoever sees the overview reads it by `seen`.
    pub async fn find(&self, actor: &Actor, id: Uuid) -> Result<StoredProperty, UseCaseError> {
        match self.seen(actor, id).await? {
            (stored, Access::Everything) => Ok(stored),
            (_, Access::Overview) => Err(UseCaseError::NotFound("property")),
        }
    }

    /// To change it. Who sees the overview already knows that it exists, so the refusal says so.
    pub async fn find_to_write(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<StoredProperty, UseCaseError> {
        match self.seen(actor, id).await? {
            (stored, Access::Everything) => Ok(stored),
            (_, Access::Overview) => Err(UseCaseError::Forbidden),
        }
    }

    /// Also of a removed one, which the caller answers for: only who sees everything of it goes on.
    pub async fn allow(&self, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        match self.writer(actor, id).await {
            Err(UseCaseError::Forbidden) => Err(UseCaseError::NotFound("property")),
            allowed => allowed.map(|_| ()),
        }
    }

    /// As `allow`, for what is written beside the property: its photos, files and authorizations.
    pub async fn writer<'a>(&self, actor: &'a Actor, id: Uuid) -> Result<Writer<'a>, UseCaseError> {
        let (repository, workspace_id) = (&self.property_repository, actor.workspace_id());
        let (property, is_removed) = match repository.find(workspace_id, id).await? {
            Some(stored) => (Some(stored.property), false),
            None => (repository.find_removed(workspace_id, id).await?, true),
        };
        let property = property.ok_or(UseCaseError::NotFound("property"))?;
        match Scope::from(actor).access(property.record()) {
            Some(Access::Everything) => Ok(Writer::of(actor, property.record())),
            Some(Access::Overview) if !is_removed => Err(UseCaseError::Forbidden),
            _ => Err(UseCaseError::NotFound("property")),
        }
    }

    async fn seen(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<(StoredProperty, Access), UseCaseError> {
        self.property_repository
            .find(actor.workspace_id(), id)
            .await?
            .and_then(|stored| {
                let access = Scope::from(actor).access(stored.property.record())?;
                Some((stored, access))
            })
            .ok_or(UseCaseError::NotFound("property"))
    }

    async fn listing(
        &self,
        actor: &Actor,
        stored: &StoredProperty,
    ) -> Result<Option<ListingDetails>, UseCaseError> {
        let mut listed = self.lines(actor, vec![stored.clone()]).await?;
        Ok(listed.pop().and_then(|one| one.listing))
    }

    /// The other ones with the same whole address or registry number, by property.
    async fn repeated(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Option<HashMap<Uuid, Vec<AddressMatch>>>, UseCaseError> {
        let scope = Scope::from(actor);
        if !scope.manages() {
            return Ok(None);
        }
        let seen = scope.seen(Access::Everything);
        let mut repeated: HashMap<Uuid, Vec<AddressMatch>> = HashMap::new();
        for (id, other) in self.property_repository.list_repeated(seen, ids).await? {
            repeated.entry(id).or_default().push(other);
        }
        Ok(Some(repeated))
    }

    pub async fn listed(
        &self,
        actor: &Actor,
        properties: Vec<StoredProperty>,
    ) -> Result<Vec<ListedProperty>, UseCaseError> {
        let ids = properties.iter().map(|one| one.property.record().id);
        let ids: Vec<Uuid> = ids.collect();
        let repeated = self.repeated(actor, &ids).await?;
        let arrivals = self
            .property_repository
            .new_arrivals(actor.workspace_id(), &ids);
        let arrivals = arrivals.await?;
        let mut lines = self.lines(actor, properties).await?;
        for line in &mut lines {
            let id = line.stored.property.record().id;
            line.may_be_repeated = repeated.as_ref().map(|found| found.contains_key(&id));
            line.is_new_arrival = arrivals.contains(&id);
        }
        Ok(lines)
    }

    async fn lines(
        &self,
        actor: &Actor,
        properties: Vec<StoredProperty>,
    ) -> Result<Vec<ListedProperty>, UseCaseError> {
        let has_captors = |stored: &StoredProperty| stored.property.record().listing.is_some();
        let captors = match properties.iter().any(has_captors) {
            true => self.captors(actor.workspace_id()).await?,
            false => Captors::default(),
        };
        let scope = Scope::from(actor);
        let line = |stored: StoredProperty| ListedProperty {
            listing: listing_details(&scope, stored.property.record(), &captors),
            may_be_repeated: None,
            is_new_arrival: false,
            stored,
        };
        Ok(properties.into_iter().map(line).collect())
    }

    async fn details(&self, actor: &Actor, id: Uuid) -> Result<PropertyDetails, UseCaseError> {
        let stored = self.find(actor, id).await?;
        let member_id = self.member_id(actor).await?;
        Ok(PropertyDetails {
            can_manage: can_manage(actor, member_id, &stored.property),
            shows_private_notes: actor.require(WRITE).is_ok(),
            listing: self.listing(actor, &stored).await?,
            site: self.site(actor, &stored).await?,
            repeated: None,
            has_referrals: self.referrals_enabled
                && actor.require(READ_CUSTOMERS).is_ok()
                && actor.channel() == Channel::Web,
            stored,
        })
    }

    async fn site(
        &self,
        actor: &Actor,
        stored: &StoredProperty,
    ) -> Result<Option<SiteDetails>, UseCaseError> {
        let Some(is_checked) = stored.is_checked_for_site else {
            return Ok(None);
        };
        let directory = &self.member_directory;
        let ids = directory
            .list_with(actor.workspace_id(), MANAGE_SITE)
            .await?;
        let names = self.names(actor.workspace_id()).await?;
        let mut checkers: Vec<String> =
            ids.iter().filter_map(|id| names.get(id).cloned()).collect();
        checkers.sort_unstable();
        Ok(Some(SiteDetails {
            is_checked,
            can_check: actor.require(MANAGE_SITE).is_ok(),
            checkers,
        }))
    }

    pub async fn member_id(&self, actor: &Actor) -> Result<Uuid, UseCaseError> {
        let members = self.member_directory.list_active(actor.workspace_id());
        members
            .await?
            .into_iter()
            .find(|member| member.user_id == actor.user_id())
            .map(|member| member.id)
            .ok_or(UseCaseError::Forbidden)
    }

    async fn captors(&self, workspace_id: Uuid) -> Result<Captors, UseCaseError> {
        let see_every_deal = self
            .member_directory
            .list_with(workspace_id, READ_ALL_CUSTOMERS);
        Ok(Captors {
            see_every_deal: see_every_deal.await?.into_iter().collect(),
            names: self.names(workspace_id).await?,
        })
    }

    pub async fn names(&self, workspace_id: Uuid) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let members = self.member_directory.list_active(workspace_id).await?;
        let names = members.into_iter().map(|member| (member.id, member.name));
        Ok(names.collect())
    }
}

#[derive(Default)]
struct Captors {
    names: HashMap<Uuid, String>,
    see_every_deal: HashSet<Uuid>,
}

fn listing_details(
    scope: &Scope,
    record: &PropertyRecord,
    captors: &Captors,
) -> Option<ListingDetails> {
    let listing = record.listing.as_ref()?;
    let captor = listing.captor_member_id;
    Some(ListingDetails {
        belongs_to: listing.belongs_to,
        captor: captor.and_then(|id| captors.names.get(&id).cloned()),
        following_captor_id: captor
            .filter(|id| captors.names.contains_key(id) && !captors.see_every_deal.contains(id)),
        is_captor: scope.is_captor(listing),
        sees_everything: scope.access(record) == Some(Access::Everything),
        can_edit: scope.can_edit(record),
        can_change_captor: scope.can_change_captor(listing),
    })
}

fn can_manage(actor: &Actor, member_id: Uuid, property: &Property) -> bool {
    Scope::from(actor).can_remove(member_id, property.record())
}
