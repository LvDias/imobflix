pub mod arrival_card;
pub mod arrive;
pub mod arrive_properties;
pub mod broker_request;
pub mod clean_up;
pub mod copy;
pub mod copy_properties;
pub mod customer;
pub mod customers;
pub mod erase_originals;
pub mod expire;
pub mod lost_files;
pub mod lost_property_files;
pub mod preview;
pub mod record;
pub mod release;
pub mod request;
pub mod settle_requests;
pub mod stuck_properties;
pub mod tell;
pub mod wait;

#[cfg(test)]
mod faulty_storage;

use std::collections::HashSet;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Actor, Storage, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::ports::{Member, MemberDirectory};
use crate::application::repositories::traits::{
    DepartureContact, DepartureDeal, DepartureProperty, DepartureSnapshot, Leaver,
};
use crate::application::scope::READ_ALL_PERMISSION;
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::entities::DealFate;

const PACKAGE_FOLDER: &str = "departure-packages";
/// Not the folder of the customers, whose cleanup erases what is not of one of them.
const PROPERTY_PACKAGE_FOLDER: &str = "departure-property-packages";

/// The answer is the SHA-256 and the size of what was read, or nothing when there is no file. What is not `expected` is
/// never written: it may be of somebody else. A copy that failed is deleted: `new_key` is of this run alone.
async fn copy_checked(
    storage: &dyn Storage,
    (from, key): (Uuid, &str),
    (to, new_key): (Uuid, &str),
    content_type: &str,
    expected: Option<&[u8]>,
) -> Result<Option<(Vec<u8>, i64)>, UseCaseError> {
    let Some(bytes) = storage.read(from, key).await? else {
        return Ok(None);
    };
    let sha256 = digest(&SHA256, &bytes).as_ref().to_vec();
    let size_bytes = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    if expected.is_some_and(|expected| expected != sha256) {
        return Ok(Some((sha256, size_bytes)));
    }
    let written = match storage.put(to, new_key, bytes, content_type).await {
        Ok(()) => storage.read(to, new_key).await,
        Err(error) => Err(error),
    };
    let failure = match written {
        Ok(Some(bytes)) if digest(&SHA256, &bytes).as_ref() == sha256 => {
            return Ok(Some((sha256, size_bytes)));
        }
        Ok(_) => UseCaseError::ExternalService("the copy of a file is not the same".into()),
        Err(error) => error,
    };
    delete_file(storage, to, new_key).await;
    Err(failure)
}

/// Shown to who works on what a broker who left still holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldShown {
    pub until: Date,
    pub broker_name: Option<String>,
}

impl HoldShown {
    pub fn new(until: Date, user_id: Uuid, members: &[Member]) -> Self {
        let broker = members.iter().find(|member| member.user_id == user_id);
        Self {
            until,
            broker_name: broker.map(|member| member.name.clone()),
        }
    }
}

/// Without `member_id`, or with their own, who asks. The owner never leaves.
async fn who_leaves(
    members: &dyn MemberDirectory,
    actor: &Actor,
    member_id: Option<Uuid>,
) -> Result<Member, UseCaseError> {
    actor.require("customer:read")?;
    let own_id = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    let member_id = member_id.unwrap_or(own_id);
    if member_id != own_id {
        actor.require(READ_ALL_PERMISSION)?;
    }
    let listed = members.list(actor.workspace_id()).await?;
    let member = listed
        .into_iter()
        .find(|member| member.id == member_id && member.is_active)
        .ok_or(UseCaseError::NotFound("member"))?;
    if member.is_owner {
        return Err(UseCaseError::Forbidden);
    }
    Ok(member)
}

impl From<&Member> for Leaver {
    fn from(member: &Member) -> Self {
        Self {
            member_id: member.id,
            user_id: member.user_id,
        }
    }
}

/// What the reader saw. The departure refuses to run on anything else.
pub fn version_of(snapshot: &DepartureSnapshot, hold_days: Option<i64>, today: Date) -> String {
    let seen = format!("{today}|{hold_days:?}|{snapshot:?}");
    digest(&SHA256, seen.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What the departure does today with each deal and customer.
pub struct Plan {
    contacts: Vec<DepartureContact>,
    pub deals: Vec<(DepartureDeal, DealFate)>,
    pub held: HashSet<Uuid>,
    properties: Vec<DepartureProperty>,
}

impl Plan {
    pub fn new(snapshot: DepartureSnapshot, today: Date) -> Self {
        let deals: Vec<_> = snapshot
            .deals
            .into_iter()
            .map(|deal| {
                let fate = deal.at_departure.fate(today);
                (deal, fate)
            })
            .collect();
        let held = deals
            .iter()
            .filter(|(_, fate)| matches!(fate, DealFate::Held(_)))
            .flat_map(|(deal, _)| deal.contact_ids.iter().copied())
            .collect();
        Self {
            contacts: snapshot.contacts,
            properties: snapshot.properties,
            deals,
            held,
        }
    }

    pub fn mine(&self) -> impl Iterator<Item = &DepartureContact> {
        self.contacts
            .iter()
            .filter(|contact| contact.is_mine && !contact.is_removed)
    }

    fn waits_for_someone(&self, property: &DepartureProperty) -> bool {
        let mut people = property.contact_ids.iter();
        people.any(|id| self.held.contains(id))
    }

    fn properties_of_the_broker(&self) -> impl Iterator<Item = &DepartureProperty> {
        self.properties
            .iter()
            .filter(|property| !property.is_of_the_agency)
    }

    pub fn going_properties(&self) -> impl Iterator<Item = &DepartureProperty> {
        self.properties_of_the_broker()
            .filter(|property| !property.is_removed && !self.waits_for_someone(property))
    }

    /// One of its people is held, so it goes with the last of them.
    pub fn waiting_properties(&self) -> impl Iterator<Item = &DepartureProperty> {
        self.properties_of_the_broker()
            .filter(|property| !property.is_removed && self.waits_for_someone(property))
    }

    /// Of the agency, without a captor from now on.
    fn staying_properties(&self) -> impl Iterator<Item = &DepartureProperty> {
        self.properties
            .iter()
            .filter(|property| property.is_of_the_agency && !property.is_removed)
    }

    fn going(&self) -> impl Iterator<Item = &DepartureContact> {
        self.mine()
            .filter(|contact| !self.held.contains(&contact.id))
    }

    /// Of someone else, and attended by who leaves.
    fn staying(&self) -> impl Iterator<Item = &DepartureContact> {
        self.contacts.iter().filter(|contact| !contact.is_mine)
    }

    fn going_deals(&self) -> impl Iterator<Item = &DepartureDeal> {
        self.deals
            .iter()
            .filter(|(_, fate)| *fate == DealFate::Goes)
            .map(|(deal, _)| deal)
    }

    /// They leave now, and arrive with the held customer.
    fn waits(&self, deal: &DepartureDeal) -> bool {
        deal.main_contact_id
            .is_some_and(|contact_id| self.held.contains(&contact_id))
    }

    /// Deals of a held customer that leave now, while the customer waits. Only what the reader opens.
    fn waiting_deals_of(&self, contact_id: Uuid) -> impl Iterator<Item = &DepartureDeal> {
        self.seen_going_deals()
            .filter(move |deal| deal.main_contact_id == Some(contact_id))
    }

    /// Not even a count says that a colleague has a deal with the customer.
    fn seen_going_deals(&self) -> impl Iterator<Item = &DepartureDeal> {
        self.going_deals().filter(|deal| deal.is_seen)
    }

    fn staying_deals(&self) -> impl Iterator<Item = &DepartureDeal> {
        self.deals
            .iter()
            .filter(|(deal, fate)| {
                deal.is_attended
                    && matches!(fate, DealFate::StaysClosed | DealFate::StaysOfTheAgency)
            })
            .map(|(deal, _)| deal)
    }
}
