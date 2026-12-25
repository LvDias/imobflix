use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::Member;

/// A property on the way to the individual account of who left, or there without all of its photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrivingProperty {
    pub package_id: Uuid,
    /// The account it left.
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub property_id: Uuid,
    pub arrived_as: Option<Uuid>,
    /// Who left. Only the customers know it.
    pub user_id: Uuid,
}

/// Of a package, and where its copy goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyFileArriving {
    pub id: Uuid,
    pub storage_key: String,
    pub new_key: String,
    pub sha256: Vec<u8>,
    pub content_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrivingPropertyPhoto {
    pub package_id: Uuid,
    pub workspace_id: Uuid,
    pub of_id: Uuid,
    pub file_id: Uuid,
}

/// What is left to erase, once it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArrivedPropertyFiles {
    /// Copied to the new account, and nothing points to them.
    pub unused: Vec<String>,
    /// Of the package.
    pub delivered: Vec<String>,
}

#[async_trait]
pub trait PropertyArrivalRepository: Send + Sync {
    /// By when the packages were checked.
    async fn waiting(&self) -> Result<Vec<ArrivingProperty>, UseCaseError>;

    /// All but the photos. None: somebody in it is still on the way.
    async fn papers(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
    ) -> Result<Option<Vec<PropertyFileArriving>>, UseCaseError>;

    /// The whole property or nothing, after its people. One whose only owners were erased never arrives, and its
    /// package is erased.
    async fn arrive(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        broker: &Member,
        papers: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError>;

    /// In the order of the album.
    async fn photos(&self, property: &ArrivingProperty) -> Result<Vec<Uuid>, UseCaseError>;

    /// The files to copy to `file_id`, in the account. Empty when the person already sent the same photo.
    /// `LimitReached` or `Refused` when the property cannot take it now.
    async fn photo(
        &self,
        photo: ArrivingPropertyPhoto,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError>;

    async fn arrive_photo(
        &self,
        photo: ArrivingPropertyPhoto,
        copied: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError>;

    /// The file of the package is missing, or is another one. True when the operation had decided to go on without
    /// it: only its line is there from now on.
    async fn give_up(&self, file_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;
}
