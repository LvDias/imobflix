use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::merge::{MergeContactsRequest, authorize_merge, find_pair};
use crate::application::repositories::traits::PrivacyRepository;
use crate::application::usecases::contact::reveal::RevealableField;

pub struct CompareContactsResponse {
    pub data: Vec<RevealableField>,
}

pub struct CompareContactsUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl CompareContactsUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MergeContactsRequest,
    ) -> Result<CompareContactsResponse, UseCaseError> {
        authorize_merge(actor)?;
        actor.require("customer:document")?;
        let [one, other] = find_pair(self.privacy_repository.as_ref(), actor, &request).await?;

        let mut data = Vec::new();
        if !one.agrees_on_document(&other) {
            data.push(RevealableField::Document);
        }
        if !one.agrees_on_rg(&other) {
            data.push(RevealableField::Rg);
        }
        Ok(CompareContactsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{Channel, Document, DocumentType, clock};
    use uuid::Uuid;

    use super::super::merge::MergeContactsUseCase;
    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::enterprise::value_objects::Rg;
    use crate::test_support::{actor, full_contact_data};

    const BOTH: [&str; 2] = ["customer:manage", "customer:document"];

    #[tokio::test]
    async fn two_origins_are_refused_before_any_document_is_compared() {
        let workspace_id = Uuid::now_v7();
        let other = ContactData {
            document: Some(Document::parse(DocumentType::Cpf, "11144477735").unwrap()),
            ..full_contact_data()
        };
        let [one, other] = [full_contact_data(), other]
            .map(|data| Contact::new(workspace_id, data, clock::now()).unwrap());
        let mut repository = InMemoryPrivacyRepository::default().with(&one).with(&other);
        repository.has_other_origins = true;
        let repository = Arc::new(repository);
        let request = || MergeContactsRequest {
            id: one.id(),
            version: 1,
            other_id: other.id(),
            other_version: 1,
        };
        let manager = actor(workspace_id, &BOTH);

        let compared = CompareContactsUseCase::new(repository.clone())
            .handle(&manager, request())
            .await;
        let merged = MergeContactsUseCase::new(repository)
            .handle(&manager, request())
            .await;

        for refused in [compared.err(), merged.err()] {
            assert!(matches!(refused, Some(UseCaseError::Refused(_))));
        }
    }

    async fn compare(
        who: &Actor,
        workspace_id: Uuid,
        [one, other]: [ContactData; 2],
        other_version: i64,
    ) -> Result<Vec<RevealableField>, u16> {
        let [one, other] =
            [one, other].map(|data| Contact::new(workspace_id, data, clock::now()).unwrap());
        let repository = InMemoryPrivacyRepository::default().with(&one).with(&other);
        let request = MergeContactsRequest {
            id: one.id(),
            version: 1,
            other_id: other.id(),
            other_version,
        };
        CompareContactsUseCase::new(Arc::new(repository))
            .handle(who, request)
            .await
            .map(|response| response.data)
            .map_err(|error| error.status().as_u16())
    }

    #[tokio::test]
    async fn it_names_only_what_both_have_and_is_not_equal() {
        let workspace_id = Uuid::now_v7();
        let manager = actor(workspace_id, &BOTH);
        let with = |document: Option<&str>, rg: Option<&str>| ContactData {
            document: document.map(|value| Document::parse(DocumentType::Cpf, value).unwrap()),
            rg: rg.map(|value| Rg::parse(value).unwrap()),
            ..full_contact_data()
        };
        let cpf = Some("52998224725");
        let (document, rg) = (RevealableField::Document, RevealableField::Rg);
        for (one, other, different) in [
            (
                with(cpf, Some("1234567")),
                with(cpf, Some("12.345-67")),
                vec![],
            ),
            (
                with(cpf, Some("1234567")),
                with(cpf, Some("7654367")),
                vec![rg],
            ),
            (with(cpf, Some("123")), with(cpf, Some("321")), vec![rg]),
            (with(cpf, Some("1234567")), with(None, None), vec![]),
            (
                with(cpf, Some("1234567")),
                with(Some("11144477735"), Some("7654367")),
                vec![document, rg],
            ),
        ] {
            for pair in [[one.clone(), other.clone()], [other, one]] {
                let found = compare(&manager, workspace_id, pair, 1).await;
                assert_eq!(found, Ok(different.clone()));
            }
        }
    }

    #[tokio::test]
    async fn it_is_refused_like_the_merge_and_also_without_the_documents() {
        let workspace_id = Uuid::now_v7();
        let machine = Actor::new(
            Uuid::now_v7(),
            workspace_id,
            BOTH.map(String::from).to_vec(),
            Channel::Mcp,
        );
        for (who, other_version, status) in [
            (actor(workspace_id, &["customer:manage"]), 1, 403),
            (actor(workspace_id, &["customer:document"]), 1, 403),
            (machine, 1, 403),
            (actor(Uuid::now_v7(), &BOTH), 1, 404),
            (actor(workspace_id, &BOTH), 9, 409),
        ] {
            let pair = [full_contact_data(), full_contact_data()];
            let refused = compare(&who, workspace_id, pair, other_version).await;
            assert_eq!(refused, Err(status));
        }
    }
}
