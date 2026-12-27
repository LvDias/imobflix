use async_trait::async_trait;
use customers::{
    DevelopmentCopied, FloorPlanLink, ListedPrice, PropertyDirectory, PropertyLock, PropertyName,
    PropertyOffer, PropertySearch, PropertyUse, RegisteredDevelopment, RegisteredFloorPlan,
    RegisteredProperty, RegisteredUnit, SearchedCategory,
};
use properties::{BuildingUse, Category, Purpose, WantedProperty};
use shared_kernel::{Actor, PageRequest, UseCaseError, clock};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct PropertiesOfDeals {
    pub pool: PgPool,
    pub is_enabled: bool,
    pub is_open_to_agencies: bool,
    pub has_developments: bool,
    pub has_units: bool,
}

fn property_use(building_use: BuildingUse) -> PropertyUse {
    match building_use {
        BuildingUse::Residential => PropertyUse::Residential,
        BuildingUse::Commercial => PropertyUse::Commercial,
    }
}

fn property_name((id, code, title, is_removed): (Uuid, String, String, bool)) -> PropertyName {
    PropertyName {
        id,
        code,
        title,
        is_removed,
    }
}

fn unknown_option() -> UseCaseError {
    UseCaseError::Internal("customers and properties do not have the same options".into())
}

fn property_offer(offer: properties::PropertyOffer) -> Result<PropertyOffer, UseCaseError> {
    let category = SearchedCategory::parse(offer.category.as_str());
    Ok(PropertyOffer {
        id: offer.id,
        code: offer.code,
        title: offer.title,
        is_available: offer.is_available,
        is_for_sale: offer.is_for_sale,
        is_for_rent: offer.is_for_rent,
        category: category.ok_or_else(unknown_option)?,
        state: offer.state,
        city: offer.city,
        district: offer.district,
        bedrooms: offer.bedrooms,
        sale_price_cents: offer.sale_price_cents,
        rent_cents: offer.rent_cents,
    })
}

fn wanted_property(search: &PropertySearch) -> Result<WantedProperty, UseCaseError> {
    let categories = search
        .categories
        .iter()
        .map(|one| Category::parse(one.as_str()));
    let purpose = search.purpose.map(|one| Purpose::parse(one.as_str()));
    Ok(WantedProperty {
        purpose: purpose
            .map(|found| found.ok_or_else(unknown_option))
            .transpose()?,
        state: search.state.clone(),
        city: search.city.clone(),
        districts: search.districts.clone(),
        categories: categories
            .collect::<Option<_>>()
            .ok_or_else(unknown_option)?,
        bedrooms_from: search.bedrooms_from,
        price_from_cents: search.price_from_cents,
        price_to_cents: search.price_to_cents,
    })
}

impl PropertiesOfDeals {
    fn is_open(&self, actor: &Actor) -> bool {
        self.is_enabled && (actor.agency_member_id().is_none() || self.is_open_to_agencies)
    }
}

#[async_trait]
impl PropertyDirectory for PropertiesOfDeals {
    fn has_properties(&self, actor: &Actor) -> bool {
        self.is_open(actor)
    }

    async fn offer(&self, actor: &Actor, id: Uuid) -> Result<Option<PropertyOffer>, UseCaseError> {
        if !self.is_open(actor) {
            return Ok(None);
        }
        let found = properties::property_offer(&self.pool, actor, id).await?;
        found.map(property_offer).transpose()
    }

    async fn wanted(
        &self,
        actor: &Actor,
        search: &PropertySearch,
        page: PageRequest,
    ) -> Result<(Vec<PropertyOffer>, u64), UseCaseError> {
        if !self.is_open(actor) {
            return Ok((Vec::new(), 0));
        }
        let wanted = wanted_property(search)?;
        let (found, total) =
            properties::wanted_properties(&self.pool, actor, &wanted, page).await?;
        let offers = found.into_iter().map(property_offer);
        Ok((offers.collect::<Result<_, _>>()?, total))
    }

    async fn names(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<PropertyName>, UseCaseError> {
        if !self.is_open(actor) {
            return Ok(Vec::new());
        }
        let named = properties::named_properties(&self.pool, actor, ids).await?;
        Ok(named.into_iter().map(property_name).collect())
    }

    async fn overviewed(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<PropertyName>, UseCaseError> {
        if !self.is_open(actor) {
            return Ok(Vec::new());
        }
        let named = properties::overviewed_properties(&self.pool, actor, ids).await?;
        Ok(named.into_iter().map(property_name).collect())
    }

    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError> {
        if !self.is_open(actor) {
            return Ok(None);
        }
        let found = properties::deal_copy(&self.pool, actor, id).await?;
        Ok(found.map(|property| RegisteredProperty {
            id: property.id,
            version: property.version,
            code: property.code,
            is_removed: property.is_removed,
            is_anonymized: property.is_anonymized,
            is_leaving: property.is_leaving,
            is_for_sale: property.is_for_sale,
            title: property.title,
            property_use: property.building_use.map(property_use),
            property_type: property.category.into(),
            sale_price_cents: property.sale_price_cents,
            owner_ids: property.owner_ids,
            captor_member_id: property.captor_member_id,
        }))
    }

    fn has_developments(&self) -> bool {
        self.has_developments
    }

    async fn find_development(
        &self,
        actor: &Actor,
        id: Uuid,
        floor_plan_id: Option<Uuid>,
    ) -> Result<Option<RegisteredDevelopment>, UseCaseError> {
        if !self.has_developments {
            return Ok(None);
        }
        let today = clock::business_date(clock::now());
        let workspace_id = actor.workspace_id();
        let found =
            properties::development_copy(&self.pool, workspace_id, id, floor_plan_id, today)
                .await?;
        Ok(found.map(|development| RegisteredDevelopment {
            id: development.id,
            version: development.version,
            catalog_version: development.catalog_version,
            is_removed: development.is_removed,
            name: development.name,
            developer_name: development.developer_name,
            property_use: development.building_use.map(property_use),
            property_type: development.category.into(),
            floor_plan: development.floor_plan.map(|plan| RegisteredFloorPlan {
                id: plan.id,
                version: plan.version,
                is_removed: plan.is_removed,
                name: plan.name,
                property_use: plan.building_use.map(property_use),
                property_type: plan.category.into(),
                price: plan.price.map(|price| ListedPrice {
                    price_cents: price.price_cents,
                    is_in_force: price.is_in_force,
                    ends_on: price.ends_on,
                }),
            }),
        }))
    }

    async fn list_floor_plans(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<FloorPlanLink>, UseCaseError> {
        if !self.has_developments {
            return Ok(Vec::new());
        }
        let plans = properties::linked_floor_plans(&self.pool, actor.workspace_id(), ids).await?;
        let links = plans
            .into_iter()
            .map(|(id, is_removed)| FloorPlanLink { id, is_removed });
        Ok(links.collect())
    }

    fn has_units(&self) -> bool {
        self.has_units
    }

    async fn find_unit(
        &self,
        actor: &Actor,
        development_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RegisteredUnit>, UseCaseError> {
        if !self.has_units {
            return Ok(None);
        }
        let mut conn = self.pool.acquire().await?;
        let found =
            properties::linked_unit(&mut conn, actor.workspace_id(), development_id, id).await?;
        Ok(found.map(|unit| RegisteredUnit {
            floor_plan_id: unit.floor_plan_id,
            price_cents: unit.price_cents,
        }))
    }
}

#[async_trait]
impl PropertyLock for PropertiesOfDeals {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
        version: i64,
    ) -> Result<(), UseCaseError> {
        properties::hold_property(conn, workspace_id, id, version).await
    }

    async fn hold_development(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        copied: DevelopmentCopied,
    ) -> Result<(), UseCaseError> {
        let versions = (copied.id, copied.version, copied.catalog_version);
        properties::hold_development(conn, workspace_id, versions, copied.floor_plan).await
    }

    /// Also with `PROPERTIES_ENABLED` off, as what was stored still belongs to someone.
    async fn owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::property_owners(conn, workspace_id, id).await
    }

    async fn hold_owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::hold_property_owners(conn, workspace_id, id).await
    }
}
