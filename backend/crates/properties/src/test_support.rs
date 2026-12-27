use std::sync::{Arc, Mutex};

use shared_kernel::{Actor, Channel, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::people::Entering;
use crate::application::ports::fakes::InMemoryOwnerDirectory;
use crate::application::ports::{Disk, DiskSpace, OwnerDirectory, PhotoSpace};
use crate::enterprise::entities::{DealStanding, DevelopmentData, FloorPlanData, PropertyData};
use crate::enterprise::value_objects::{Availability, Category, Purpose};
use crate::infra::database::{HeldCustomer, MemberLock, NamedCustomer, OwnerLock, ReservedDeals};

pub fn actor(workspace_id: Uuid, permissions: &[&str]) -> Actor {
    let permissions = permissions.iter().map(|name| name.to_string()).collect();
    Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Web)
}

pub fn flat() -> PropertyData {
    PropertyData::new(
        Purpose::Sale,
        Category::Apartment,
        ["GO", "Goiânia", "Setor Bueno"].map(String::from),
    )
}

pub fn tower() -> DevelopmentData {
    DevelopmentData::new(
        "Residencial Inventado".into(),
        "Construtora Exemplo".into(),
        Category::Apartment,
        ["GO", "Goiânia", "Setor Bueno"].map(String::from),
    )
}

pub fn two_bedrooms() -> FloorPlanData {
    FloorPlanData {
        name: "2 quartos".into(),
        category: Category::Apartment,
        private_area: Some(65.into()),
        total_area: None,
        bedrooms: Some(2),
        suites: None,
        bathrooms: None,
        parking_spaces: None,
        rooms: None,
        floors: None,
        private_bathroom: None,
        availability: Availability::Available,
    }
}

pub async fn migrated(pool: &PgPool) {
    shared_kernel::migrate(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
}

pub struct FixedDisk(pub DiskSpace);

impl Disk for FixedDisk {
    fn space(&self) -> Result<DiskSpace, UseCaseError> {
        Ok(self.0)
    }
}

pub fn photo_space(account_bytes: i64, total_bytes: i64, free_percent: u64) -> PhotoSpace {
    let disk = DiskSpace {
        total_bytes: 100_000_000_000,
        free_bytes: 1_000_000_000 * free_percent,
    };
    PhotoSpace {
        account_bytes,
        total_bytes,
        disk: Arc::new(FixedDisk(disk)),
    }
}

pub fn ample_space() -> PhotoSpace {
    photo_space(10_000_000_000, 20_000_000_000, 50)
}

/// Nobody leaves nor changes of role. Only an agency asks it.
pub struct SteadyMembers;

#[async_trait::async_trait]
impl MemberLock for SteadyMembers {
    /// Whoever receives may do the same as who writes.
    async fn hold(
        &self,
        _: &mut sqlx::PgConnection,
        actor: &Actor,
        receiver: Option<Uuid>,
    ) -> Result<Option<Actor>, UseCaseError> {
        assert!(actor.agency_member_id().is_some());
        Ok(receiver.map(|id| actor.clone().in_agency(id)))
    }
}

/// The open deals and the unit of each one. Everybody sees them, except the hidden ones.
#[derive(Default)]
pub struct DealsOfUnits {
    pub open: Mutex<Vec<(Uuid, Uuid)>>,
    pub hidden: Mutex<Vec<Uuid>>,
}

impl DealsOfUnits {
    pub fn link(&self, unit_id: Uuid) -> Uuid {
        let deal_id = Uuid::now_v7();
        self.open.lock().unwrap().push((deal_id, unit_id));
        deal_id
    }

    pub fn end(&self, deal_id: Uuid) {
        self.open.lock().unwrap().retain(|(id, _)| *id != deal_id);
    }
}

#[async_trait::async_trait]
impl ReservedDeals for DealsOfUnits {
    async fn hold(
        &self,
        conn: &mut sqlx::PgConnection,
        actor: &Actor,
        deal_id: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let is_open = self.open.lock().unwrap().contains(&(deal_id, unit_id));
        Ok(is_open && !self.seen(conn, actor, &[deal_id]).await?.is_empty())
    }

    async fn standing(
        &self,
        _: &mut sqlx::PgConnection,
        _: Uuid,
        reserved: &[(Uuid, Uuid)],
    ) -> Result<Vec<(Uuid, DealStanding)>, UseCaseError> {
        let open = self.open.lock().unwrap();
        let standings = reserved.iter().map(|pair| match open.contains(pair) {
            true => (pair.0, DealStanding::Open),
            false => (pair.0, DealStanding::Over),
        });
        Ok(standings.collect())
    }

    async fn has_open(
        &self,
        _: &mut sqlx::PgConnection,
        _: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let open = self.open.lock().unwrap();
        Ok(open.iter().any(|(_, unit)| *unit == unit_id))
    }

    async fn seen(
        &self,
        _: &mut sqlx::PgConnection,
        _: &Actor,
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let hidden = self.hidden.lock().unwrap();
        let seen = deal_ids.iter().filter(|id| !hidden.contains(id));
        Ok(seen.copied().collect())
    }
}

pub struct NoCustomers;

#[async_trait::async_trait]
impl OwnerLock for NoCustomers {
    async fn hold(
        &self,
        _: &mut sqlx::PgConnection,
        _: &Actor,
        _: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn hold_for_rental(
        &self,
        conn: &mut sqlx::PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        self.hold(conn, actor, entering).await
    }

    async fn read_named(
        &self,
        _: &mut sqlx::PgConnection,
        _: Uuid,
        _: &[Uuid],
        _: bool,
    ) -> Result<Vec<NamedCustomer>, UseCaseError> {
        Ok(Vec::new())
    }
}

/// Holds nothing, and leaves out who is not in the directory.
pub struct CustomersOf(pub Arc<InMemoryOwnerDirectory>);

#[async_trait::async_trait]
impl OwnerLock for CustomersOf {
    async fn hold(
        &self,
        _: &mut sqlx::PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        let mut found = self.0.list(actor, &entering.seen).await?;
        let referred = self
            .0
            .list_of_property(actor, Uuid::nil(), &entering.referred);
        found.extend(referred.await?);
        let held = found.into_iter().map(|contact| HeldCustomer {
            id: contact.id,
            brought_by: self.0.brought_by(contact.id),
            is_asked_to_be_erased: false,
            is_retained: false,
        });
        Ok(held.collect())
    }

    async fn hold_for_rental(
        &self,
        conn: &mut sqlx::PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        self.hold(conn, actor, entering).await
    }

    async fn read_named(
        &self,
        _: &mut sqlx::PgConnection,
        _: Uuid,
        ids: &[Uuid],
        _: bool,
    ) -> Result<Vec<NamedCustomer>, UseCaseError> {
        let named = ids.iter().map(|id| NamedCustomer {
            id: *id,
            brought_by: self.0.brought_by(*id),
            is_held: false,
        });
        Ok(named.collect())
    }
}
