use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{BlockAtDeparture, DealAtDeparture, FileAtDeparture, HoldFact};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leaver {
    pub member_id: Uuid,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureContact {
    pub id: Uuid,
    pub name: String,
    pub is_mine: bool,
    pub is_removed: bool,
    pub has_another_assignee: bool,
    /// By the text searched, or true without one.
    pub is_found: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureDeal {
    pub id: Uuid,
    pub property_title: Option<String>,
    pub main_contact_id: Option<Uuid>,
    /// None when the reader does not see this customer.
    pub main_contact_name: Option<String>,
    pub closed_on: Option<Date>,
    /// Of who leaves, whoever main is.
    pub contact_ids: Vec<Uuid>,
    pub is_attended: bool,
    pub is_seen: bool,
    pub at_departure: DealAtDeparture,
    pub ended_by_others: Vec<HoldFact>,
}

/// Everything read at one instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureSnapshot {
    pub contacts: Vec<DepartureContact>,
    pub deals: Vec<DepartureDeal>,
    pub reviews: (i64, i64),
    /// Changes with any data, file or record of the customers who go.
    pub mark: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureFile {
    pub id: Uuid,
    pub name: String,
    pub at_departure: FileAtDeparture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureContactDetail {
    pub blocks: Vec<BlockAtDeparture>,
    /// Only what the reader can open.
    pub files: Vec<DepartureFile>,
    pub has_mixed_deal: bool,
}

#[async_trait]
pub trait DepartureRepository: Send + Sync {
    async fn snapshot(
        &self,
        reader: Scope,
        leaver: Leaver,
        text: Option<&str>,
    ) -> Result<DepartureSnapshot, UseCaseError>;

    /// Only a customer that who leaves brought and still has.
    async fn contact(
        &self,
        reader: Scope,
        leaver: Leaver,
        contact_id: Uuid,
    ) -> Result<Option<DepartureContactDetail>, UseCaseError>;
}
