use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::DocumentOwner;
use crate::enterprise::entities::ContactDocument;
use crate::infra::http::options::DocumentKindDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListContactDocumentsQuery {
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
}

impl ListContactDocumentsQuery {
    pub fn owner(self) -> Result<DocumentOwner, UseCaseError> {
        match (self.contact_id, self.deal_id) {
            (Some(id), None) => Ok(DocumentOwner::Contact(id)),
            (None, Some(id)) => Ok(DocumentOwner::Deal(id)),
            _ => Err(UseCaseError::validation(
                "contact_id",
                "Informe o cliente ou o negócio, só um deles.",
            )),
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterContactDocumentQuery {
    pub kind: DocumentKindDto,
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct ContactDocumentDto {
    id: Uuid,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    kind: DocumentKindDto,
    file_name: String,
    content_type: &'static str,
    size_bytes: i64,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<&ContactDocument> for ContactDocumentDto {
    fn from(document: &ContactDocument) -> Self {
        let data = document.data();
        Self {
            id: document.id(),
            contact_id: data.contact_id,
            deal_id: data.deal_id,
            kind: data.kind.into(),
            file_name: data.file_name.clone(),
            content_type: data.file_type.as_str(),
            size_bytes: data.size_bytes,
            created_at: data.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ContactDocumentResponse {
    pub data: ContactDocumentDto,
}

#[derive(Serialize, ToSchema)]
pub struct ContactDocumentListResponse {
    pub data: Vec<ContactDocumentDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ContactDocumentLinkDto {
    pub url: String,
}

#[derive(Serialize, ToSchema)]
pub struct RevealContactDocumentResponse {
    pub data: ContactDocumentLinkDto,
}
