use std::sync::Arc;

use shared_kernel::{Actor, Channel, Document, DocumentType, Encryption, UseCaseError, clock};
use sqlx::{PgConnection, PgPool};
use time::macros::date;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{Member, RegisteredProperty};
use crate::application::repositories::traits::{
    ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, CopyOutside, DealUnit, Departed,
    DepartedProperty, DepartureProperty, ErasedProperties, Exported, ExportedAuthorization,
    ExportedProperty, ExportedRental, ExportedRentalTransfer, KeptOriginals, LeftUnits,
    OwnedProperty, PersonRental, PropertiesOnTheWay, PropertiesPreview, PropertyFile,
    PropertyFileArriving, PropertyReferrals, PropertyToCopy,
};
use crate::application::scope::{READ_ALL_PERMISSION, Scope};
use crate::enterprise::entities::{
    Activity, Address, Contact, ContactData, Deal, DealData, DealParty, LeadFormData, Property,
    SITE_FORM_NOTICE,
};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadIntent, LeadSource, LegalBasis, MaritalStatus,
    PartyRole, PropertyUse, Rg, SiteAddress, WhatsApp,
};
use crate::infra::database::{
    OwnedProperties, PropertiesLeaving, PropertyArrival, PropertyPackage, RentalsOnTheWay,
    activities, contacts, deals, stages,
};

pub fn actor(workspace_id: Uuid, permissions: &[&str]) -> Actor {
    Actor::new(
        Uuid::now_v7(),
        workspace_id,
        permissions
            .iter()
            .chain(&[READ_ALL_PERMISSION])
            .map(|value| value.to_string())
            .collect(),
        Channel::Web,
    )
}

pub fn broker(workspace_id: Uuid) -> Actor {
    let permissions = [
        "customer:read",
        "customer:write",
        "customer:document",
        "deal:close",
    ];
    Actor::new(
        Uuid::now_v7(),
        workspace_id,
        permissions.map(String::from).to_vec(),
        Channel::Web,
    )
    .in_agency(Uuid::now_v7())
}

pub fn encryption() -> Encryption {
    Encryption::from_hex(&"02".repeat(32)).unwrap()
}

pub fn full_contact_data() -> ContactData {
    let text = |value: &str| Some(value.to_string());
    ContactData {
        contact_type: ContactType::Person,
        name: "Ana Inventada".into(),
        whatsapp: WhatsApp::parse("62900000001").unwrap(),
        email: Some(Email::parse("ana@example.com").unwrap()),
        document: Some(Document::parse(DocumentType::Cpf, "52998224725").unwrap()),
        rg: Some(Rg::parse("1234567").unwrap()),
        rg_issuer: text("SSP/GO"),
        birth_date: Some(date!(1985 - 03 - 12)),
        marital_status: Some(MaritalStatus::Married),
        profession: text("Arquiteta"),
        address: Address {
            zip_code: text("74000000"),
            street: text("Rua das Flores"),
            number: text("10"),
            complement: text("Casa 2"),
            district: text("Centro"),
            city: text("Goiânia"),
            state: text("GO"),
        },
        profiles: vec![ContactProfile::Buyer, ContactProfile::Investor],
        notes: text("Prefere manhã"),
        first_contact_on: date!(2026 - 12 - 01),
        source: Some(LeadSource::Organic),
        legal_basis: LegalBasis::PreContract,
        external_reference: text("PLANILHA-7"),
    }
}

pub fn deal_data(stage_id: Uuid, buyers: &[&Contact]) -> DealData {
    DealData {
        stage_id,
        position: 0,
        property: Property::default(),
        value_cents: None,
        fee: None,
        contract_url: None,
        ending: None,
        description: None,
        due_on: None,
        assignees: Vec::new(),
        parties: buyers
            .iter()
            .map(|contact| DealParty {
                contact_id: contact.id(),
                role: PartyRole::Buyer,
            })
            .collect(),
        external_reference: None,
    }
}

pub fn lead_form_data() -> LeadFormData {
    LeadFormData {
        name: "Página de lançamentos".into(),
        intent: LeadIntent::Buy,
        sites: vec![SiteAddress::parse("https://www.exemplo.com.br").unwrap()],
        consent_text: "Autorizo o contato.".into(),
        notice: Some(SITE_FORM_NOTICE.into()),
        policy_url: None,
        policy_name: None,
        is_active: true,
    }
}

pub fn buyer(contact_id: Uuid) -> DealParty {
    DealParty {
        contact_id,
        role: PartyRole::Buyer,
    }
}

pub fn deal_with(workspace_id: Uuid, stage_id: Uuid, parties: Vec<DealParty>) -> Deal {
    let data = DealData {
        parties,
        ..deal_data(stage_id, &[])
    };
    Deal::new(workspace_id, data).unwrap()
}

pub fn registered_property() -> RegisteredProperty {
    RegisteredProperty {
        id: Uuid::now_v7(),
        version: 3,
        code: "IM-0001".into(),
        is_removed: false,
        is_anonymized: false,
        is_leaving: false,
        owner_ids: Some(Vec::new()),
        captor_member_id: None,
        is_for_sale: true,
        title: "Apartamento de 3 quartos, Setor Bueno".into(),
        property_use: Some(PropertyUse::Residential),
        property_type: "Apartamento".into(),
        sale_price_cents: Some(35_000_000),
    }
}

pub fn member(name: &str, is_active: bool) -> Member {
    Member {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        name: name.into(),
        is_owner: false,
        is_active,
        is_in_agency: false,
        sees_all_customers: true,
    }
}

pub async fn insert_contact(pool: &PgPool, workspace_id: Uuid, name: &str) -> Contact {
    let now = clock::now();
    let whatsapp = WhatsApp::parse("62900000001").unwrap();
    let data = ContactData::named(name.into(), whatsapp, now);
    let contact = Contact::new(workspace_id, data, now).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, None)
        .await
        .unwrap();
    contact
}

pub async fn insert_deal(pool: &PgPool, buyers: &[&Contact]) -> Deal {
    let workspace_id = buyers[0].workspace_id();
    let mut tx = pool.begin().await.unwrap();
    let stages = stages::list(&mut tx, workspace_id, false).await.unwrap();
    let position: i64 = sqlx::query_scalar(
        "SELECT coalesce(max(position), 0) + 1 FROM customers.deals WHERE stage_id = $1",
    )
    .bind(stages[0].id())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let data = DealData {
        position,
        ..deal_data(stages[0].id(), buyers)
    };
    let deal = Deal::new(workspace_id, data).unwrap();
    deals::insert(
        &mut tx,
        Scope::everything_in(deal.workspace_id()),
        &deal,
        None,
        clock::now(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    deal
}

pub async fn activities_of_deal(pool: &PgPool, workspace_id: Uuid, deal_id: Uuid) -> Vec<Activity> {
    let sql = format!(
        "SELECT {} FROM customers.activities WHERE workspace_id = $1 AND deal_id = $2 ORDER BY id",
        activities::COLUMNS
    );
    sqlx::query_as::<_, activities::ActivityRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(deal_id)
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_into().unwrap())
        .collect()
}

struct NoProperties;

/// What the real ones do is tested in `app`, with both modules.
pub fn no_properties() -> Arc<dyn OwnedProperties> {
    Arc::new(NoProperties)
}

#[async_trait::async_trait]
impl OwnedProperties for NoProperties {
    async fn list_arriving(
        &self,
        _: &mut PgConnection,
    ) -> Result<Vec<ArrivingProperty>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn package_people(
        &self,
        _: &mut PgConnection,
        _: Uuid,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn hold_package(&self, _: &mut PgConnection, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn open_account(&self, _: &mut PgConnection, _: Uuid) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn papers_to_arrive(
        &self,
        _: &mut PgConnection,
        _: Uuid,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn arrive(
        &self,
        _: &mut PgConnection,
        _: PropertyArrival<'_>,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        Ok(ArrivedPropertyFiles::default())
    }

    async fn erase_package(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn rentals_on_the_way(
        &self,
        _: &mut PgConnection,
        _: Departed,
    ) -> Result<RentalsOnTheWay, UseCaseError> {
        Ok(RentalsOnTheWay::default())
    }

    async fn erase_from_packages(
        &self,
        _: &mut PgConnection,
        _: Departed,
        _: bool,
        _: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn photos_to_arrive(
        &self,
        _: &mut PgConnection,
        _: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn photo_to_arrive(
        &self,
        _: &mut PgConnection,
        _: ArrivingPropertyPhoto,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn arrive_photo(
        &self,
        _: &mut PgConnection,
        _: ArrivingPropertyPhoto,
        _: &[PropertyFileArriving],
        _: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        Ok(ArrivedPropertyFiles::default())
    }

    async fn give_up_file(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: OffsetDateTime,
        _: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn list_to_copy(
        &self,
        _: &mut PgConnection,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn people_to_copy(
        &self,
        _: &mut PgConnection,
        _: &PropertyToCopy,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn files_to_copy(
        &self,
        _: &mut PgConnection,
        _: &PropertyToCopy,
        _: &[Uuid],
        _: OffsetDateTime,
    ) -> Result<Vec<PropertyFile>, UseCaseError> {
        Ok(Vec::new())
    }

    fn has_room_for(&self, _: i64) -> Result<bool, UseCaseError> {
        Ok(true)
    }

    async fn store_package(
        &self,
        _: &mut PgConnection,
        _: PropertyPackage<'_>,
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn package_keys_in_use(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn originals_due(
        &self,
        _: &mut PgConnection,
        _: Date,
        _: OffsetDateTime,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn hold_original(
        &self,
        _: &mut PgConnection,
        _: &PropertyToCopy,
        _: Date,
        _: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn property_outside(
        &self,
        _: &mut PgConnection,
        _: &PropertyToCopy,
        _: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError> {
        Ok(CopyOutside {
            files: Vec::new(),
            arrived_without_a_file: false,
            lost_originals: Vec::new(),
        })
    }

    async fn erase_original(
        &self,
        _: &mut PgConnection,
        _: &PropertyToCopy,
        _: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn count_kept_originals(
        &self,
        _: &mut PgConnection,
        _: Date,
    ) -> Result<KeptOriginals, UseCaseError> {
        Ok(KeptOriginals::default())
    }

    async fn last_copies(
        &self,
        _: &mut PgConnection,
        _: Option<Uuid>,
    ) -> Result<Vec<(Uuid, Option<OffsetDateTime>)>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn lock(&self, _: &mut PgConnection, _: Uuid, _: Uuid) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn lock_for_departure(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn list_captured(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<DepartureProperty>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn leave(
        &self,
        _: &mut PgConnection,
        _: &Actor,
        _: PropertiesLeaving<'_>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn lock_waiting(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[Uuid],
        _: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn would_waiting_leave(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn waiting_leave(
        &self,
        _: &mut PgConnection,
        _: &Actor,
        _: Uuid,
        _: &[Uuid],
        _: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn list_departed(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<DepartedProperty>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn on_the_way(
        &self,
        _: &mut PgConnection,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<(Uuid, PropertiesOnTheWay)>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn wait_for_who_left(
        &self,
        _: &mut PgConnection,
        _: &[Uuid],
    ) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn list_only_copies(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn developer_names(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn units_of(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<DealUnit>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn leave_units(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<LeftUnits, UseCaseError> {
        Ok(LeftUnits::default())
    }

    async fn list_rentals(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn export_rentals(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<Exported<ExportedRental>>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn export_rental_transfers(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<Exported<ExportedRentalTransfer>>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn export_referrals(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
        _: Option<Uuid>,
    ) -> Result<PropertyReferrals, UseCaseError> {
        Ok(PropertyReferrals::default())
    }

    async fn erase_referrer(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn owns_any(&self, _: &mut PgConnection, _: Uuid, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn is_named(&self, _: &mut PgConnection, _: Uuid, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn captors(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn list(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn preview(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<PropertiesPreview, UseCaseError> {
        Ok(PropertiesPreview::default())
    }

    async fn export_authorizations(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<Exported<ExportedAuthorization>>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn export(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<Exported<ExportedProperty>>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn move_owner(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: [Uuid; 2],
        _: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn erase_owner(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: Uuid,
        _: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError> {
        Ok(ErasedProperties::default())
    }
}

pub async fn wait_until_blocked(pool: &PgPool, expected: i64) {
    let mut blocked: i64 = 0;
    for _ in 0..500 {
        blocked = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked == expected {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("{blocked} waiting instead of {expected}");
}

/// A write that waits for the first of these records, by id, holds none of the others: two of them never wait for
/// each other.
pub async fn holds_by_id<T>(pool: &PgPool, ids: &[Uuid], write: impl Future<Output = T>) -> T {
    assert!(ids.len() > 1 && ids.is_sorted());
    let hold = "SELECT FROM customers.contacts WHERE id = $1 FOR UPDATE NOWAIT";
    let mut holder = pool.begin().await.unwrap();
    sqlx::query(hold)
        .bind(ids[0])
        .execute(&mut *holder)
        .await
        .unwrap();
    let look = async {
        wait_until_blocked(pool, 1).await;
        for id in &ids[1..] {
            let free = sqlx::query(hold).bind(id).execute(&mut *holder).await;
            assert!(free.is_ok(), "{id} was already held");
        }
        holder.rollback().await.unwrap();
    };
    tokio::join!(write, look).0
}

/// Holds the outbox, the last write of a registration, until both requests wait: neither saw what the other registers.
pub async fn both_past_the_first_reading<T>(
    pool: &PgPool,
    one: impl Future<Output = T>,
    other: impl Future<Output = T>,
) -> (T, T) {
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE")
        .execute(&mut *holder)
        .await
        .unwrap();
    let release = async {
        let mut blocked: i64 = 0;
        for _ in 0..500 {
            blocked = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                 AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if blocked == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        holder.rollback().await.unwrap();
        blocked
    };
    let (one, other, blocked) = tokio::join!(one, other, release);
    assert_eq!(blocked, 2);
    (one, other)
}
