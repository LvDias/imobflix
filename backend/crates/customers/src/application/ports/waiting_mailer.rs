use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Says how many customers wait and until when: never the name of one, nor of the agency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingEmail {
    pub id: Uuid,
    pub user_id: Uuid,
    pub customers: usize,
    /// Properties of theirs wait too: never how many.
    pub has_properties: bool,
    pub last_day: Date,
}

/// Never the name of the customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestEmail {
    pub id: Uuid,
    pub user_id: Uuid,
    pub departure_id: Uuid,
    /// The name the person accepted.
    pub agency_name: Option<String>,
    /// None: the request has no term.
    pub answer_until: Option<Date>,
    /// Contested before leaving, and asked again.
    pub contested_before: bool,
}

/// Whose files are lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LostBy {
    Customer(Uuid),
    Property(Uuid),
}

/// The operation goes on without files of who left. Only ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LossEmail {
    pub departure_id: Uuid,
    pub of: LostBy,
    pub loss_ids: Vec<Uuid>,
    pub holds_from: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StuckBy {
    /// Missing, changed or could not be read.
    File,
    /// Any other error: the database, a copy that takes too long, a full disk.
    System,
}

/// It was not copied or did not arrive. Only ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct StuckProperty {
    pub departure_id: Uuid,
    pub property_id: Uuid,
    pub by: StuckBy,
}

impl StuckProperty {
    pub fn new(departure_id: Uuid, property_id: Uuid, error: &UseCaseError) -> Self {
        let by = match error {
            UseCaseError::ExternalService(_) => StuckBy::File,
            _ => StuckBy::System,
        };
        Self {
            departure_id,
            property_id,
            by,
        }
    }
}

#[async_trait]
pub trait WaitingMailer: Send + Sync {
    /// On the day of the departure. `last_day`: of the first documents to be erased, only while a routine does it.
    async fn tell_who_left(
        &self,
        id: Uuid,
        user_id: Uuid,
        customers: i64,
        has_properties: bool,
        last_day: Option<Date>,
    ) -> Result<(), UseCaseError>;
    /// A customer who left with them asked the agency for something.
    async fn tell_of_request(&self, email: &RequestEmail) -> Result<(), UseCaseError>;
    /// The address is read now, not at the departure.
    async fn send(&self, email: &WaitingEmail) -> Result<(), UseCaseError>;
    /// Tells the operation how many people were not reached today.
    async fn alert(&self, people: i64) -> Result<(), UseCaseError>;
    /// Tells the operation that requests of customers had no e-mail for days. The same id all `day`,
    /// so that the provider sends only one.
    async fn alert_of_requests(&self, day: Date) -> Result<(), UseCaseError>;
    /// Tells the operation that the agency keeps a customer who left, because the copy outside it is not
    /// whole. The same id all `day` too.
    async fn alert_of_originals(&self, day: Date) -> Result<(), UseCaseError>;
    /// Tells the operation which properties of who left wait, and whether for a file. The same id all `day` for the
    /// same text.
    async fn alert_of_properties(
        &self,
        day: Date,
        stuck: &[StuckProperty],
    ) -> Result<(), UseCaseError>;
    /// Tells the operation of a decision that it can still undo.
    async fn alert_of_loss(&self, email: &LossEmail) -> Result<(), UseCaseError>;
}
