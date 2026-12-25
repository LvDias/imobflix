pub mod correct;
pub mod end;
pub mod get_situation;
pub mod list;
pub mod list_changes;
pub mod list_notices;
pub mod register;
pub mod reveal;
pub mod send_file;

use std::sync::Arc;

use shared_kernel::{Actor, Storage, UploadedFile, UseCaseError, clock};
use uuid::Uuid;

use super::document::erase_file;
use super::photo::send::is_refusal;
use super::property::PropertyDesk;
use crate::application::people::PropertyPeople;
use crate::application::ports::{OwnerContact, OwnerDirectory};
use crate::application::repositories::traits::{AuthorizationRepository, OwnerRepository};
use crate::application::scope::Writer;
use crate::enterprise::entities::{
    Authorization, SignedFile, Standing, Terms, is_replaced, standing,
};

/// The signed one, as it arrived.
pub struct SentFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// What the person fills in.
pub struct AuthorizationForm {
    pub terms: Terms,
    pub signer_ids: Vec<Uuid>,
}

pub struct AuthorizationView {
    pub authorization: Authorization,
    pub standing: Standing,
    /// Not once another one took its place, when only the signed file is.
    pub is_changeable: bool,
    pub signers: Vec<OwnerContact>,
}

#[derive(Clone)]
pub struct AuthorizationDesk {
    pub property_desk: PropertyDesk,
    pub authorization_repository: Arc<dyn AuthorizationRepository>,
    pub owner_repository: Arc<dyn OwnerRepository>,
    pub owner_directory: Arc<dyn OwnerDirectory>,
    pub storage: Arc<dyn Storage>,
}

impl AuthorizationDesk {
    async fn views(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<Vec<AuthorizationView>, UseCaseError> {
        self.property_desk.allow(actor, property_id).await?;
        self.views_of(actor, property_id).await
    }

    /// For who already may see them.
    async fn views_of(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<Vec<AuthorizationView>, UseCaseError> {
        let all = self
            .authorization_repository
            .list(actor.workspace_id(), property_id)
            .await?;
        let ids = all.iter().flat_map(|one| &one.record().signer_ids);
        let mut ids: Vec<Uuid> = ids.copied().collect();
        ids.sort_unstable();
        ids.dedup();
        let contacts = self
            .owner_directory
            .list_of_property(actor, property_id, &ids)
            .await?;
        let today = clock::business_date(clock::now());
        let view = |one: &Authorization| AuthorizationView {
            standing: standing(&all, one, today),
            is_changeable: !is_replaced(&all, one, today),
            signers: contacts
                .iter()
                .filter(|contact| one.record().signer_ids.contains(&contact.id))
                .cloned()
                .collect(),
            authorization: one.clone(),
        };
        Ok(all.iter().map(view).collect())
    }

    async fn view(
        &self,
        actor: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<AuthorizationView, UseCaseError> {
        find(self.views(actor, property_id).await?, id)
    }

    async fn view_to_write<'a>(
        &self,
        actor: &'a Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<(Writer<'a>, AuthorizationView), UseCaseError> {
        let writer = self.property_desk.writer(actor, property_id).await?;
        let view = find(self.views_of(actor, property_id).await?, id)?;
        Ok((writer, view))
    }

    async fn changeable<'a>(
        &self,
        actor: &'a Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<(Writer<'a>, Authorization), UseCaseError> {
        let (writer, view) = self.view_to_write(actor, property_id, id).await?;
        if !view.is_changeable {
            return Err(UseCaseError::Refused(
                "Outra autorização já tomou o lugar desta, que não pode mais ser alterada.".into(),
            ));
        }
        Ok((writer, view.authorization))
    }

    /// `there` are the ones who already gave it.
    async fn people(
        &self,
        actor: &Actor,
        property_id: Uuid,
        there: &[Uuid],
    ) -> Result<PropertyPeople, UseCaseError> {
        let (repository, directory) = (&*self.owner_repository, &*self.owner_directory);
        PropertyPeople::read(actor, property_id, repository, directory, there).await
    }

    async fn store(
        &self,
        actor: &Actor,
        file: UploadedFile,
        signed: &SignedFile,
    ) -> Result<(), UseCaseError> {
        let (key, content_type) = (&signed.storage_key, file.file_type().as_str());
        self.storage
            .put(actor.workspace_id(), key, file.into_bytes(), content_type)
            .await
    }

    /// Only when it is certain that nothing points to it. Otherwise the cleanup decides.
    async fn erase_refused(&self, actor: &Actor, file: Option<&SignedFile>, error: &UseCaseError) {
        if let Some(file) = file.filter(|_| is_refusal(error)) {
            let storage = self.storage.as_ref();
            erase_file(storage, actor.workspace_id(), &file.storage_key).await;
        }
    }
}

fn find(views: Vec<AuthorizationView>, id: Uuid) -> Result<AuthorizationView, UseCaseError> {
    views
        .into_iter()
        .find(|view| view.authorization.record().id == id)
        .ok_or(UseCaseError::NotFound("property authorization"))
}

fn read_file(file: SentFile) -> Result<(UploadedFile, SignedFile), UseCaseError> {
    let uploaded = UploadedFile::parse(file.bytes)?;
    let size = i64::try_from(uploaded.size()).map_err(|_| UploadedFile::too_large())?;
    let signed = SignedFile::new(file.file_name, uploaded.file_type(), size, clock::now())?;
    Ok((uploaded, signed))
}
