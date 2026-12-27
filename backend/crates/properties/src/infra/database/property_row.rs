use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::StoredProperty;
use crate::enterprise::entities::{Listing, Property, PropertyData, PropertyRecord};
use crate::enterprise::value_objects::{
    BelongsTo, Category, Guarantee, Purpose, Status, TaxPeriod,
};

pub const DATA_COLUMNS: [&str; 38] = [
    "purpose",
    "category",
    "title",
    "title_is_manual",
    "sale_price_cents",
    "accepts_financing",
    "accepts_exchange",
    "rent_cents",
    "guarantees",
    "available_from",
    "condominium_fee_cents",
    "property_tax_cents",
    "property_tax_period",
    "private_area",
    "total_area",
    "bedrooms",
    "suites",
    "bathrooms",
    "parking_spaces",
    "rooms",
    "floors",
    "floor",
    "built_in",
    "furnished",
    "private_bathroom",
    "condominium_name",
    "state",
    "city",
    "district",
    "zip_code",
    "street",
    "street_number",
    "complement",
    "block",
    "unit",
    "reference_points",
    "description",
    "private_notes",
];

macro_rules! bind_data {
    ($query:expr, $data:expr) => {
        $query
            .bind($data.purpose.as_str())
            .bind($data.category.as_str())
            .bind($data.title())
            .bind($data.manual_title.is_some())
            .bind($data.sale_price_cents)
            .bind($data.accepts_financing)
            .bind($data.accepts_exchange)
            .bind($data.rent_cents)
            .bind(
                $data
                    .guarantees
                    .iter()
                    .map(|guarantee| guarantee.as_str())
                    .collect::<Vec<_>>(),
            )
            .bind($data.available_from)
            .bind($data.condominium_fee_cents)
            .bind($data.property_tax_cents)
            .bind($data.property_tax_period.map(|period| period.as_str()))
            .bind($data.private_area)
            .bind($data.total_area)
            .bind($data.bedrooms)
            .bind($data.suites)
            .bind($data.bathrooms)
            .bind($data.parking_spaces)
            .bind($data.rooms)
            .bind($data.floors)
            .bind($data.floor)
            .bind($data.built_in)
            .bind($data.furnished)
            .bind($data.private_bathroom)
            .bind(&$data.condominium_name)
            .bind(&$data.state)
            .bind(&$data.city)
            .bind(&$data.district)
            .bind(&$data.zip_code)
            .bind(&$data.street)
            .bind(&$data.number)
            .bind(&$data.complement)
            .bind(&$data.block)
            .bind(&$data.unit)
            .bind(&$data.reference_points)
            .bind(&$data.description)
            .bind(&$data.private_notes)
    };
}
pub(super) use bind_data;

pub fn placeholders(first: usize) -> String {
    let numbers = first..first + DATA_COLUMNS.len();
    let numbers: Vec<_> = numbers.map(|number| format!("${number}")).collect();
    numbers.join(", ")
}

pub fn stored<T>(column: &str, value: Option<T>) -> Result<T, UseCaseError> {
    value.ok_or_else(|| UseCaseError::Internal(format!("invalid {column} in the database")))
}

#[derive(sqlx::FromRow)]
pub struct PropertyRow {
    id: Uuid,
    workspace_id: Uuid,
    code_number: i32,
    registered_by_member_id: Uuid,
    belongs_to: Option<String>,
    captor_member_id: Option<Uuid>,
    status: String,
    version: i64,
    anonymized_at: Option<OffsetDateTime>,
    is_leaving: bool,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    has_price_history: bool,
    is_checked_for_site: Option<bool>,
    purpose: String,
    category: String,
    title: String,
    title_is_manual: bool,
    sale_price_cents: Option<i64>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    rent_cents: Option<i64>,
    guarantees: Vec<String>,
    available_from: Option<Date>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<String>,
    private_area: Option<Decimal>,
    total_area: Option<Decimal>,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    rooms: Option<i16>,
    floors: Option<i16>,
    floor: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    condominium_name: Option<String>,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    private_notes: Option<String>,
}

pub fn columns() -> String {
    format!(
        "p.id, p.workspace_id, p.code_number, p.registered_by_member_id, \
         p.belongs_to, p.captor_member_id, p.status, p.version, p.anonymized_at, \
         p.leaving_since IS NOT NULL AS is_leaving, p.created_at, p.updated_at, EXISTS (SELECT 1 FROM properties.price_changes c \
         WHERE c.workspace_id = p.workspace_id AND c.property_id = p.id \
         AND c.from_cents IS NOT NULL) AS has_price_history, \
         (SELECT l.is_checked FROM properties.site_listings l \
         WHERE l.workspace_id = p.workspace_id AND l.property_id = p.id AND l.is_chosen) AS is_checked_for_site, p.{}",
        DATA_COLUMNS.join(", p.")
    )
}

pub(super) fn listing(
    belongs_to: Option<String>,
    captor_member_id: Option<Uuid>,
) -> Result<Option<Listing>, UseCaseError> {
    let Some(value) = belongs_to else {
        return Ok(None);
    };
    Ok(Some(Listing {
        belongs_to: stored("properties.belongs_to", BelongsTo::parse(&value))?,
        captor_member_id,
    }))
}

impl TryFrom<PropertyRow> for StoredProperty {
    type Error = UseCaseError;

    fn try_from(row: PropertyRow) -> Result<Self, UseCaseError> {
        let data = PropertyData {
            purpose: stored("properties.purpose", Purpose::parse(&row.purpose))?,
            category: stored("properties.category", Category::parse(&row.category))?,
            manual_title: row.title_is_manual.then_some(row.title),
            sale_price_cents: row.sale_price_cents,
            accepts_financing: row.accepts_financing,
            accepts_exchange: row.accepts_exchange,
            rent_cents: row.rent_cents,
            guarantees: row
                .guarantees
                .iter()
                .map(|value| stored("properties.guarantees", Guarantee::parse(value)))
                .collect::<Result<_, _>>()?,
            available_from: row.available_from,
            condominium_fee_cents: row.condominium_fee_cents,
            property_tax_cents: row.property_tax_cents,
            property_tax_period: row
                .property_tax_period
                .map(|value| stored("properties.property_tax_period", TaxPeriod::parse(&value)))
                .transpose()?,
            private_area: row.private_area,
            total_area: row.total_area,
            bedrooms: row.bedrooms,
            suites: row.suites,
            bathrooms: row.bathrooms,
            parking_spaces: row.parking_spaces,
            rooms: row.rooms,
            floors: row.floors,
            floor: row.floor,
            built_in: row.built_in,
            furnished: row.furnished,
            private_bathroom: row.private_bathroom,
            condominium_name: row.condominium_name,
            state: row.state,
            city: row.city,
            district: row.district,
            zip_code: row.zip_code,
            street: row.street,
            number: row.street_number,
            complement: row.complement,
            block: row.block,
            unit: row.unit,
            reference_points: row.reference_points,
            description: row.description,
            private_notes: row.private_notes,
        };
        let listing = listing(row.belongs_to, row.captor_member_id)?;
        Ok(Self {
            property: Property::restore(PropertyRecord {
                id: row.id,
                workspace_id: row.workspace_id,
                code_number: row.code_number,
                registered_by_member_id: row.registered_by_member_id,
                listing,
                status: stored("properties.status", Status::parse(&row.status))?,
                version: row.version,
                anonymized_at: row.anonymized_at,
                is_leaving: row.is_leaving,
                data,
            }),
            has_price_history: row.has_price_history,
            is_checked_for_site: row.is_checked_for_site,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}
