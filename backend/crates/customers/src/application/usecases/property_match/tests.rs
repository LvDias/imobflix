use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::list_contacts::{ListMatchingContactsRequest, ListMatchingContactsUseCase};
use super::list_properties::{ListMatchingPropertiesRequest, ListMatchingPropertiesUseCase};
use super::save_search::{SavePropertySearchRequest, SavePropertySearchUseCase};
use crate::application::ports::PropertyOffer;
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::repositories::traits::{
    PropertySearchAudit, PropertySearchRepository, SearchingContact, StoredPropertySearch,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::PropertySearch;
use crate::enterprise::value_objects::{SearchPurpose, SearchedCategory};
use crate::test_support::actor;

/// One customer, who looks for `search`, and who suits every property.
struct OneCustomer {
    search: PropertySearch,
}

#[async_trait]
impl PropertySearchRepository for OneCustomer {
    async fn find(&self, _: Scope, _: Uuid) -> Result<Option<StoredPropertySearch>, UseCaseError> {
        let search = self.search.clone();
        Ok(Some(StoredPropertySearch { search, version: 1 }))
    }

    async fn save(
        &self,
        _: Scope,
        _: Uuid,
        _: Uuid,
        _: PropertySearch,
        _: Option<i64>,
        _: PropertySearchAudit<'_>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn list_searching(
        &self,
        _: Scope,
        _: &PropertyOffer,
        _: PageRequest,
    ) -> Result<(Vec<SearchingContact>, u64), UseCaseError> {
        let contact = SearchingContact {
            contact_id: Uuid::now_v7(),
            name: "Eva Inventada".into(),
            search: self.search.clone(),
        };
        Ok((vec![contact], 1))
    }
}

fn offer(is_available: bool) -> PropertyOffer {
    PropertyOffer {
        id: Uuid::now_v7(),
        code: "IM-0001".into(),
        title: "Casa Inventada".into(),
        is_available,
        is_for_sale: true,
        is_for_rent: false,
        category: SearchedCategory::House,
        state: "GO".into(),
        city: "Goiânia".into(),
        district: "Centro".into(),
        bedrooms: Some(3),
        sale_price_cents: None,
        rent_cents: None,
    }
}

fn of_houses() -> PropertySearch {
    PropertySearch {
        categories: vec![SearchedCategory::House],
        ..Default::default()
    }
}

const BOTH: &[&str] = &["customer:read", "customer:write", "property:read"];

async fn properties_for(who: &Actor, search: PropertySearch) -> Result<(usize, u64), UseCaseError> {
    let directory =
        InMemoryPropertyDirectory::default().with_offer(who.workspace_id(), offer(true));
    let use_case =
        ListMatchingPropertiesUseCase::new(Arc::new(OneCustomer { search }), Arc::new(directory));
    let request = ListMatchingPropertiesRequest {
        contact_id: Uuid::now_v7(),
        page: PageRequest::default(),
    };
    let response = use_case.handle(who, request).await?;
    Ok((response.data.len(), response.meta.total))
}

async fn contacts_for(
    who: &Actor,
    account: Uuid,
    is_available: bool,
) -> Result<(usize, bool, u64), UseCaseError> {
    let offer = offer(is_available);
    let property_id = offer.id;
    let directory = InMemoryPropertyDirectory::default().with_offer(account, offer);
    let search = of_houses();
    let use_case =
        ListMatchingContactsUseCase::new(Arc::new(OneCustomer { search }), Arc::new(directory));
    let request = ListMatchingContactsRequest {
        property_id,
        page: PageRequest::default(),
    };
    let response = use_case.handle(who, request).await?;
    Ok((
        response.data.len(),
        response.is_available,
        response.meta.total,
    ))
}

#[tokio::test]
async fn a_search_with_nothing_filled_asks_for_no_property() {
    let ana = actor(Uuid::now_v7(), BOTH);
    let only_purpose = PropertySearch {
        purpose: Some(SearchPurpose::Sale),
        ..Default::default()
    };
    for (search, expected) in [
        (PropertySearch::default(), (0, 0)),
        (only_purpose, (0, 0)),
        (of_houses(), (1, 1)),
    ] {
        assert_eq!(properties_for(&ana, search).await.unwrap(), expected);
    }
}

#[tokio::test]
async fn nobody_is_counted_for_a_property_that_is_not_offered_or_not_found() {
    let ana = actor(Uuid::now_v7(), BOTH);
    let account = ana.workspace_id();
    let listed = contacts_for(&ana, account, true).await;
    assert_eq!(listed.unwrap(), (1, true, 1));
    let listed = contacts_for(&ana, account, false).await;
    assert_eq!(listed.unwrap(), (0, false, 0));
    let foreign = contacts_for(&ana, Uuid::now_v7(), true).await;
    assert_eq!(foreign.unwrap_err().status(), 404);
}

#[tokio::test]
async fn both_lists_need_to_read_customers_and_properties() {
    for permission in ["customer:read", "property:read"] {
        let ana = actor(Uuid::now_v7(), &[permission]);
        let refused = properties_for(&ana, of_houses()).await.unwrap_err();
        assert_eq!(refused.status(), 403, "{permission}");
        let refused = contacts_for(&ana, ana.workspace_id(), true).await;
        assert_eq!(refused.unwrap_err().status(), 403, "{permission}");
    }
}

#[tokio::test]
async fn a_search_is_checked_and_needs_to_write_customers() {
    let save = async |permissions: &[&str], search: PropertySearch| {
        let one = OneCustomer {
            search: PropertySearch::default(),
        };
        let directory = InMemoryPropertyDirectory::default();
        let use_case = SavePropertySearchUseCase::new(Arc::new(one), Arc::new(directory));
        let request = SavePropertySearchRequest {
            contact_id: Uuid::now_v7(),
            search,
            version: None,
        };
        let who = actor(Uuid::now_v7(), permissions);
        let saved = use_case.handle(&who, request).await;
        saved.map_err(|error| error.status().as_u16())
    };
    let without_a_state = PropertySearch {
        city: Some("Goiânia".into()),
        ..Default::default()
    };
    assert_eq!(save(BOTH, of_houses()).await, Ok(()));
    assert_eq!(save(BOTH, without_a_state).await, Err(422));
    assert_eq!(save(&["customer:read"], of_houses()).await, Err(403));
}
