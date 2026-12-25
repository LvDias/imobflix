use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::copy_checked;
use crate::application::ports::{Member, MemberDirectory};
use crate::application::repositories::traits::{
    ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, PropertyArrivalRepository,
    PropertyFileArriving,
};
use crate::application::usecases::contact_document::delete_file;

/// The cleanup of the account erases in an hour a file that nothing points to.
const MOST_TO_COPY: Duration = Duration::minutes(30);

/// Delivers the properties to the individual account of who left, after their people, and then photo by photo.
pub struct ArrivePropertiesUseCase {
    pub arrivals: Arc<dyn PropertyArrivalRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
}

impl ArrivePropertiesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut accounts = HashMap::new();
        for property in self.arrivals.waiting().await? {
            let user_id = property.user_id;
            if let Entry::Vacant(account) = accounts.entry(user_id) {
                account.insert(self.account_of(user_id).await.unwrap_or_else(|error| {
                    tracing::error!(%user_id, %error, "the account of who left was not read, will run again");
                    None
                }));
            }
            let Some(Some((workspace_id, broker))) = accounts.get(&user_id) else {
                continue;
            };
            let delivered = self.deliver(&property, *workspace_id, broker, now).await;
            if let Err(error) = delivered {
                let departure_id = property.departure_id;
                tracing::error!(%departure_id, %error, "a property of who left did not arrive whole, will run again");
            }
        }
        Ok(())
    }

    async fn account_of(&self, user_id: Uuid) -> Result<Option<(Uuid, Member)>, UseCaseError> {
        let Some(workspace_id) = self.members.individual_account_of(user_id).await? else {
            return Ok(None);
        };
        let members = self.members.list(workspace_id).await?;
        let broker = members.into_iter().find(|member| member.user_id == user_id);
        Ok(broker.map(|broker| (workspace_id, broker)))
    }

    async fn deliver(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        broker: &Member,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if property.arrived_as.is_none() {
            let Some(papers) = self.arrivals.papers(property, workspace_id).await? else {
                return Ok(());
            };
            let started = clock::now();
            let copied = self.copy(property, workspace_id, &papers).await;
            let arrived = match copied {
                Ok(()) if clock::now() - started > MOST_TO_COPY => Err(UseCaseError::Internal(
                    "the files of a property took too long".into(),
                )),
                Ok(()) => {
                    let arrivals = &self.arrivals;
                    arrivals
                        .arrive(property, workspace_id, broker, &papers, now)
                        .await
                }
                Err(error) => Err(error),
            };
            self.finish(property, workspace_id, arrived).await?;
        }
        for of_id in self.arrivals.photos(property).await? {
            let photo = ArrivingPropertyPhoto {
                package_id: property.package_id,
                workspace_id,
                of_id,
                file_id: Uuid::now_v7(),
            };
            match self.deliver_photo(property, photo).await {
                // In the order of the album: the ones after it wait too.
                Err(UseCaseError::LimitReached { .. } | UseCaseError::Refused(_)) => break,
                delivered => delivered?,
            }
        }
        Ok(())
    }

    async fn deliver_photo(
        &self,
        property: &ArrivingProperty,
        photo: ArrivingPropertyPhoto,
    ) -> Result<(), UseCaseError> {
        let files = self.arrivals.photo(photo).await?;
        let arrived = match self.copy(property, photo.workspace_id, &files).await {
            Ok(()) => self.arrivals.arrive_photo(photo, &files).await,
            Err(error) => Err(error),
        };
        self.finish(property, photo.workspace_id, arrived).await
    }

    /// All of them or none.
    async fn copy(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        files: &[PropertyFileArriving],
    ) -> Result<(), UseCaseError> {
        for (index, file) in files.iter().enumerate() {
            if let Err(error) = self.copy_one(property, workspace_id, file).await {
                for copied in &files[..index] {
                    delete_file(self.storage.as_ref(), workspace_id, &copied.new_key).await;
                }
                return Err(error);
            }
        }
        Ok(())
    }

    async fn copy_one(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        file: &PropertyFileArriving,
    ) -> Result<(), UseCaseError> {
        let from = (property.departure_id, file.storage_key.as_str());
        let to = (workspace_id, file.new_key.as_str());
        let storage = self.storage.as_ref();
        let expected = Some(file.sha256.as_slice());
        let copied = copy_checked(storage, from, to, &file.content_type, expected).await?;
        if copied.as_ref().map(|(sha256, _)| sha256.as_slice()) != expected {
            return Err(UseCaseError::ExternalService(
                "a file of a package is not the one that was checked".into(),
            ));
        }
        Ok(())
    }

    /// What nothing points to goes at once. After an error in the transaction it may have been written, so the
    /// copies are left for the cleanup of the account, which asks the database.
    async fn finish(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        arrived: Result<ArrivedPropertyFiles, UseCaseError>,
    ) -> Result<(), UseCaseError> {
        let storage = self.storage.as_ref();
        let ArrivedPropertyFiles { unused, delivered } = arrived?;
        for key in unused {
            delete_file(storage, workspace_id, &key).await;
        }
        for key in delivered {
            delete_file(storage, property.departure_id, &key).await;
        }
        Ok(())
    }
}
