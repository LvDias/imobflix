use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::contact_event;
use crate::application::repositories::traits::{ContactRecord, ContactRepository, RefusalDetail};

pub struct RemoveContactRequest {
    pub id: Uuid,
}

pub struct RemoveContactResponse {
    pub data: ContactRecord,
}

pub struct RemoveContactUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl RemoveContactUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContactRequest,
    ) -> Result<RemoveContactResponse, UseCaseError> {
        actor.require("customer:write")?;

        let data = self
            .contact_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let contact = &data.contact;
        let audit = contact_event(actor, AuditAction::Deleted, Some(contact), contact)?;
        self.contact_repository
            .remove(actor.into(), request.id, detail(actor), audit)
            .await?;

        Ok(RemoveContactResponse { data })
    }
}

/// In an agency the property may be of a captor that the person does not see.
fn detail(actor: &Actor) -> RefusalDetail {
    let may = |permission| actor.require(permission).is_ok();
    if actor.agency_member_id().is_some() && !may("property:manage") {
        RefusalDetail::Neutral
    } else if may("customer:document") {
        RefusalDetail::Whole
    } else {
        RefusalDetail::WithoutRentals
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[test]
    fn only_who_sees_every_property_is_told_which_one_keeps_the_customer() {
        use RefusalDetail::{Neutral, Whole, WithoutRentals};
        let (document, manage) = ("customer:document", "property:manage");
        for (permissions, alone, in_agency) in [
            (&[document, manage][..], Whole, Whole),
            (&[document][..], Whole, Neutral),
            (&[manage][..], WithoutRentals, WithoutRentals),
            (&[][..], WithoutRentals, Neutral),
        ] {
            let person = actor(Uuid::now_v7(), permissions);
            assert_eq!(detail(&person), alone, "{permissions:?}");
            let person = person.in_agency(Uuid::now_v7());
            assert_eq!(detail(&person), in_agency, "{permissions:?}");
        }
    }

    #[tokio::test]
    async fn a_contact_leaves_once_and_never_while_in_a_deal() {
        let workspace_id = Uuid::now_v7();
        let saved = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let id = saved.id();
        let busy = Arc::new(InMemoryContactRepository::default().with(&saved));
        busy.attach_deal(id);
        let free = Arc::new(InMemoryContactRepository::default().with(&saved));
        let remove = async |repository: &Arc<InMemoryContactRepository>, who: &Actor| {
            RemoveContactUseCase::new(repository.clone())
                .handle(who, RemoveContactRequest { id })
                .await
                .map(|_| ())
                .map_err(|error| error.status().as_u16())
        };
        let writer = actor(workspace_id, &["customer:write"]);

        assert_eq!(remove(&busy, &writer).await, Err(409));
        assert_eq!(busy.stored().len(), 1);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(remove(&free, &stranger).await, Err(404));
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(remove(&free, &reader).await, Err(403));
        assert_eq!(remove(&free, &writer).await, Ok(()));
        assert_eq!(remove(&free, &writer).await, Err(404));
        let audits = free.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].payload["action"], "deleted");
    }
}
