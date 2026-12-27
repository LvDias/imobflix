use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{
    AddressMatch, ArrivalToReview, HistoryEvent, HistoryLine, PricedLine, PropertyFilter,
    PropertySort, RemovedProperty, StatePlaces,
};
use crate::application::usecases::photo::PhotoView;
use crate::application::usecases::property::changes::PropertyChanges;
use crate::application::usecases::property::get_overview::GetPropertyOverviewResponse;
use crate::application::usecases::property::list::ListPropertiesRequest;
use crate::application::usecases::property::list_captors::Captor;
use crate::application::usecases::property::list_matches::ListPropertyMatchesRequest;
use crate::application::usecases::property::register::RegisterPropertyRequest;
use crate::application::usecases::property::{
    ListedProperty, ListingDetails, PropertyDetails, SiteDetails,
};
use crate::enterprise::entities::PriceChange;
use crate::enterprise::value_objects::{ArrivedAuthorization, Guarantee, Status};
use crate::infra::http::options::{
    PropertyAreaUnitDto, PropertyArrivalFilterDto, PropertyAuthorizationFilterDto,
    PropertyBelongsToDto, PropertyCategoryDto, PropertyGuaranteeDto, PropertyMissingDto,
    PropertyPriceKindDto, PropertyPurposeDto, PropertySectionDto, PropertySideFilterDto,
    PropertySortDto, PropertyStatusDto, PropertyStatusFilterDto, PropertyTaxPeriodDto, sent,
};
use crate::infra::http::photo::dto::PropertyPhotoDto;

fn date(value: String) -> Result<Date, UseCaseError> {
    Date::parse(&value, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::validation("available_from", "Informe uma data válida."))
}

pub fn area(field: &str, value: String) -> Result<Decimal, UseCaseError> {
    let is_plain = value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    value
        .parse()
        .ok()
        .filter(|_| is_plain)
        .ok_or_else(|| UseCaseError::validation(field, "Informe a área, como 82,5."))
}

pub fn small(field: &str, value: i64) -> Result<i16, UseCaseError> {
    i16::try_from(value).map_err(|_| UseCaseError::validation(field, "Informe um número válido."))
}

pub fn parsed<A, B>(
    value: Option<Option<A>>,
    parse: impl Fn(A) -> Result<B, UseCaseError>,
) -> Result<Option<Option<B>>, UseCaseError> {
    value.map(|value| value.map(parse).transpose()).transpose()
}

fn list(value: Option<Option<Vec<PropertyGuaranteeDto>>>) -> Option<Vec<Guarantee>> {
    value.map(|value| {
        let guarantees = value.unwrap_or_default().into_iter();
        guarantees.map(Into::into).collect()
    })
}

fn chosen<A, B: From<A>>(field: &str, value: Option<Option<A>>) -> Result<Option<B>, UseCaseError> {
    match value {
        Some(None) => Err(UseCaseError::validation(field, "Escolha uma opção.")),
        value => Ok(value.flatten().map(Into::into)),
    }
}

fn required<A, B: From<A>>(field: &str, value: Option<A>) -> Result<B, UseCaseError> {
    value
        .map(Into::into)
        .ok_or_else(|| UseCaseError::validation(field, "Escolha uma opção."))
}

macro_rules! property_body {
    ($description:tt, $body:ident { $($first:tt)* }) => {
        #[derive(Deserialize, ToSchema)]
        #[schema(description = $description)]
        pub struct $body {
            $($first)*
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            title: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            sale_price_cents: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<bool>)]
            accepts_financing: Option<Option<bool>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<bool>)]
            accepts_exchange: Option<Option<bool>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            rent_cents: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<Vec<PropertyGuaranteeDto>>)]
            guarantees: Option<Option<Vec<PropertyGuaranteeDto>>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>, format = Date)]
            available_from: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            condominium_fee_cents: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            property_tax_cents: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<PropertyTaxPeriodDto>)]
            property_tax_period: Option<Option<PropertyTaxPeriodDto>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>, example = "82.5")]
            private_area: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>, example = "82.5")]
            total_area: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            bedrooms: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            suites: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            bathrooms: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            parking_spaces: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            rooms: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            floors: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            floor: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<i64>)]
            built_in: Option<Option<i64>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<bool>)]
            furnished: Option<Option<bool>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<bool>)]
            private_bathroom: Option<Option<bool>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            condominium_name: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            zip_code: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            street: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            number: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            complement: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            block: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            unit: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<Vec<String>>)]
            reference_points: Option<Option<Vec<String>>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            description: Option<Option<String>>,
            #[serde(default, deserialize_with = "sent")]
            #[schema(value_type = Option<String>)]
            private_notes: Option<Option<String>>,
        }

        impl $body {
            fn details(self) -> Result<PropertyChanges, UseCaseError> {
                Ok(PropertyChanges {
                    purpose: None,
                    category: None,
                    state: None,
                    city: None,
                    district: None,
                    manual_title: self.title,
                    sale_price_cents: self.sale_price_cents,
                    accepts_financing: self.accepts_financing,
                    accepts_exchange: self.accepts_exchange,
                    rent_cents: self.rent_cents,
                    guarantees: list(self.guarantees),
                    available_from: parsed(self.available_from, date)?,
                    condominium_fee_cents: self.condominium_fee_cents,
                    property_tax_cents: self.property_tax_cents,
                    property_tax_period: self.property_tax_period.map(|value| value.map(Into::into)),
                    private_area: parsed(self.private_area, |value| area("private_area", value))?,
                    total_area: parsed(self.total_area, |value| area("total_area", value))?,
                    bedrooms: parsed(self.bedrooms, |value| small("bedrooms", value))?,
                    suites: parsed(self.suites, |value| small("suites", value))?,
                    bathrooms: parsed(self.bathrooms, |value| small("bathrooms", value))?,
                    parking_spaces: parsed(self.parking_spaces, |value| small("parking_spaces", value))?,
                    rooms: parsed(self.rooms, |value| small("rooms", value))?,
                    floors: parsed(self.floors, |value| small("floors", value))?,
                    floor: parsed(self.floor, |value| small("floor", value))?,
                    built_in: parsed(self.built_in, |value| small("built_in", value))?,
                    furnished: self.furnished,
                    private_bathroom: self.private_bathroom,
                    condominium_name: self.condominium_name,
                    zip_code: self.zip_code,
                    street: self.street,
                    number: self.number,
                    complement: self.complement,
                    block: self.block,
                    unit: self.unit,
                    reference_points: self.reference_points.map(Option::unwrap_or_default),
                    description: self.description,
                    private_notes: self.private_notes,
                })
            }
        }
    };
}

property_body!(
    "Only action_id, purpose, category, state, city and district are required. action_id is made once per form: a repetition answers the first property. belongs_to says who the owner authorized: required in an agency and refused in an individual account. A field that the category or the purpose does not have is refused",
    RegisterPropertyBody {
        action_id: Uuid,
        #[schema(value_type = PropertyPurposeDto, required = true)]
        purpose: Option<PropertyPurposeDto>,
        #[schema(value_type = PropertyCategoryDto, required = true)]
        category: Option<PropertyCategoryDto>,
        belongs_to: Option<PropertyBelongsToDto>,
        #[serde(default)]
        #[schema(required = true)]
        state: String,
        #[serde(default)]
        #[schema(required = true)]
        city: String,
        #[serde(default)]
        #[schema(required = true)]
        district: String,
    }
);

impl RegisterPropertyBody {
    pub fn request(mut self) -> Result<RegisterPropertyRequest, UseCaseError> {
        Ok(RegisterPropertyRequest {
            action_id: self.action_id,
            purpose: required("purpose", self.purpose)?,
            category: required("category", self.category)?,
            belongs_to: self.belongs_to.map(Into::into),
            place: [&mut self.state, &mut self.city, &mut self.district].map(std::mem::take),
            changes: self.details()?,
        })
    }
}

property_body!(
    "Omit a field to keep the saved value, send null to clear it. accepts_loss confirms that a change of category or purpose drops what no longer fits; without it the answer is 422 on accepts_loss, with the list in the message",
    UpdatePropertyBody {
        pub version: i64,
        #[serde(default)]
        pub accepts_loss: bool,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<PropertyPurposeDto>)]
        purpose: Option<Option<PropertyPurposeDto>>,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<PropertyCategoryDto>)]
        category: Option<Option<PropertyCategoryDto>>,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<String>)]
        state: Option<Option<String>>,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<String>)]
        city: Option<Option<String>>,
        #[serde(default, deserialize_with = "sent")]
        #[schema(value_type = Option<String>)]
        district: Option<Option<String>>,
    }
);

impl UpdatePropertyBody {
    pub fn changes(mut self) -> Result<PropertyChanges, UseCaseError> {
        Ok(PropertyChanges {
            purpose: chosen("purpose", self.purpose)?,
            category: chosen("category", self.category)?,
            state: self.state.take().map(Option::unwrap_or_default),
            city: self.city.take().map(Option::unwrap_or_default),
            district: self.district.take().map(Option::unwrap_or_default),
            ..self.details()?
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePropertyCaptorBody {
    pub version: i64,
    pub member_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
pub struct SetPropertyStatusBody {
    pub version: i64,
    pub status: PropertyStatusDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Without zip_code or number nothing is found. The street tells two apart only when both have it and the postal code ends in 000, which is the single one of a town: without it here, two streets of a town look the same. except_id is the property being edited"
)]
pub struct PropertyMatchesBody {
    zip_code: Option<String>,
    number: Option<String>,
    street: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    except_id: Option<Uuid>,
}

impl From<PropertyMatchesBody> for ListPropertyMatchesRequest {
    fn from(body: PropertyMatchesBody) -> Self {
        Self {
            zip_code: body.zip_code,
            number: body.number,
            street: body.street,
            complement: body.complement,
            block: body.block,
            unit: body.unit,
            except_id: body.except_id,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PropertyPageQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemovePropertyQuery {
    #[param(required = true)]
    pub version: Option<i64>,
}

/// What the list takes in the address and the search in the body.
#[derive(Deserialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
#[schema(as = SearchPropertiesBody)]
pub struct ListPropertiesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(max_length = 200)]
    text: Option<String>,
    purpose: Option<PropertyPriceKindDto>,
    #[param(inline)]
    status: Option<PropertyStatusFilterDto>,
    category: Option<PropertyCategoryDto>,
    state: Option<String>,
    city: Option<String>,
    district: Option<String>,
    price_from: Option<i64>,
    price_to: Option<i64>,
    #[param(minimum = 1, maximum = 5)]
    bedrooms_from: Option<i16>,
    /// Leaves out, also from the total, the ones emptied with an anonymized owner, which no deal can take.
    without_anonymized: Option<bool>,
    /// expiring: from 30 days before the end, and after it. missing: also when it was ended by hand.
    /// With purpose, only what counts for it.
    #[param(inline)]
    authorization: Option<PropertyAuthorizationFilterDto>,
    /// Only in an agency. agency and captors: whose it is. mine: the ones the person is the captor of, of either.
    #[param(inline)]
    belongs_to: Option<PropertySideFilterDto>,
    /// Only in an agency: a member_id of /properties/captors. Another one finds nothing.
    captor: Option<Uuid>,
    /// Only for the owner and the admins of an agency. Another person finds nothing with true.
    may_be_repeated: Option<bool>,
    /// Only for the owner and the admins of an agency: the ones whose captor left. Another person finds nothing with true.
    without_captor: Option<bool>,
    /// The ones that arrived from an agency and nobody marked as seen, for the total of the block and of the filter. Then, without status, of any status.
    #[param(inline)]
    arrival: Option<PropertyArrivalFilterDto>,
    #[param(inline)]
    sort: Option<PropertySortDto>,
}

impl ListPropertiesQuery {
    pub fn into_request(self) -> Result<ListPropertiesRequest, UseCaseError> {
        Ok(ListPropertiesRequest {
            page: PageRequest::new(self.page, self.per_page)?,
            side: self.belongs_to.map(Into::into),
            filter: self.filter(),
        })
    }

    fn filter(self) -> PropertyFilter {
        let default = || match self.arrival {
            Some(PropertyArrivalFilterDto::Pending) => Status::ALL.to_vec(),
            None => Status::ON_OFFER.to_vec(),
        };
        PropertyFilter {
            text: self.text,
            owner_ids: Vec::new(),
            code_number: None,
            purpose: self.purpose.map(Into::into),
            statuses: self
                .status
                .map_or_else(default, PropertyStatusFilterDto::statuses),
            category: self.category.map(Into::into),
            state: self.state,
            city: self.city,
            district: self.district,
            price_from: self.price_from,
            price_to: self.price_to,
            bedrooms_from: self.bedrooms_from,
            without_anonymized: self.without_anonymized.unwrap_or(false),
            authorization: self.authorization.map(Into::into),
            belongs_to: None,
            captor_member_ids: self.captor.into_iter().collect(),
            may_be_repeated: self.may_be_repeated.unwrap_or(false),
            without_captor: self.without_captor.unwrap_or(false),
            new_arrivals: self.arrival.is_some(),
            sort: self.sort.map_or(PropertySort::Updated, Into::into),
        }
    }
}

pub fn shown_area(area: Option<Decimal>) -> Option<String> {
    area.map(|area| area.normalize().to_string())
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Areas are decimal text with a dot; total_area is in total_area_unit. automatic_title is what the title would be without title_is_manual. monthly_total_cents is the rent with the condominium fee and a month of the property tax. private_notes comes only to who may change the property. can_manage says whether the person may remove it. has_price_history says whether a price changed after it was informed. With anonymized_at the data left with the owner: the property takes no change but the removal, and missing is empty"
)]
struct PropertyDto {
    id: Uuid,
    version: i64,
    #[schema(example = "IM-0042")]
    code: String,
    status: PropertyStatusDto,
    title_is_manual: bool,
    automatic_title: String,
    title: String,
    purpose: PropertyPurposeDto,
    category: PropertyCategoryDto,
    sale_price_cents: Option<i64>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    rent_cents: Option<i64>,
    guarantees: Vec<PropertyGuaranteeDto>,
    #[schema(format = Date)]
    available_from: Option<String>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<PropertyTaxPeriodDto>,
    private_area: Option<String>,
    total_area: Option<String>,
    total_area_unit: PropertyAreaUnitDto,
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
    number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    private_notes: Option<Option<String>>,
    monthly_total_cents: Option<i64>,
    missing: Vec<PropertyMissingDto>,
    can_manage: bool,
    /// Left out in an individual account.
    #[serde(skip_serializing_if = "Option::is_none")]
    listing: Option<PropertyListingDto>,
    /// Left out when the property is not on the site of the broker.
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<PropertySiteDto>,
    /// Up to 5 others with the same whole address or registry number. Only for the owner and the admins of an agency, and only when the property is read: the answer to who saves it says nothing of them.
    #[serde(skip_serializing_if = "Option::is_none")]
    may_be_repeated_of: Option<Vec<RepeatedPropertyDto>>,
    has_price_history: bool,
    /// Left out while the referrals are off, and for who does not read the customers.
    #[serde(skip_serializing_if = "Option::is_none")]
    has_referrals: Option<bool>,
    #[serde(with = "time::serde::rfc3339::option")]
    anonymized_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<PropertyDetails> for PropertyDto {
    fn from(details: PropertyDetails) -> Self {
        let stored = details.stored;
        let record = stored.property.record();
        let data = record.data.clone();
        Self {
            id: record.id,
            version: record.version,
            code: stored.property.code(),
            status: record.status.into(),
            title_is_manual: data.manual_title.is_some(),
            automatic_title: data.automatic_title(),
            monthly_total_cents: data.monthly_total_cents(),
            missing: match record.anonymized_at {
                Some(_) => Vec::new(),
                None => data.missing().into_iter().map(Into::into).collect(),
            },
            anonymized_at: record.anonymized_at,
            can_manage: details.can_manage,
            listing: details.listing.map(Into::into),
            site: details.site.map(Into::into),
            may_be_repeated_of: details
                .repeated
                .map(|others| others.into_iter().map(Into::into).collect()),
            has_price_history: stored.has_price_history,
            has_referrals: details.has_referrals.then_some(true),
            created_at: stored.created_at,
            updated_at: stored.updated_at,
            title: data.title(),
            purpose: data.purpose.into(),
            category: data.category.into(),
            sale_price_cents: data.sale_price_cents,
            accepts_financing: data.accepts_financing,
            accepts_exchange: data.accepts_exchange,
            rent_cents: data.rent_cents,
            guarantees: data.guarantees.into_iter().map(Into::into).collect(),
            available_from: data.available_from.map(|date| date.to_string()),
            condominium_fee_cents: data.condominium_fee_cents,
            property_tax_cents: data.property_tax_cents,
            property_tax_period: data.property_tax_period.map(Into::into),
            private_area: shown_area(data.private_area),
            total_area: shown_area(data.total_area),
            total_area_unit: data.category.total_area_unit().into(),
            bedrooms: data.bedrooms,
            suites: data.suites,
            bathrooms: data.bathrooms,
            parking_spaces: data.parking_spaces,
            rooms: data.rooms,
            floors: data.floors,
            floor: data.floor,
            built_in: data.built_in,
            furnished: data.furnished,
            private_bathroom: data.private_bathroom,
            condominium_name: data.condominium_name,
            state: data.state,
            city: data.city,
            district: data.district,
            zip_code: data.zip_code,
            street: data.street,
            number: data.number,
            complement: data.complement,
            block: data.block,
            unit: data.unit,
            reference_points: data.reference_points,
            description: data.description,
            private_notes: details.shows_private_notes.then_some(data.private_notes),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The property is on the site of the broker. A change of city or district takes it out until its texts are checked again: is_checked is then false. checkers: the names of who may check it, for a person with can_check false"
)]
struct PropertySiteDto {
    is_checked: bool,
    can_check: bool,
    checkers: Vec<String>,
}

impl From<SiteDetails> for PropertySiteDto {
    fn from(site: SiteDetails) -> Self {
        Self {
            is_checked: site.is_checked,
            can_check: site.can_check,
            checkers: site.checkers,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Only in an agency. belongs_to: agency, or captor when the owner authorized the broker. captor is who looks after it today, null when nobody does. sees_everything: the whole record opens, and not only the overview. can_change_captor is of the owner and the admins, for a property of the agency"
)]
struct PropertyListingDto {
    belongs_to: PropertyBelongsToDto,
    captor: Option<PropertyAuthorDto>,
    /// The captor as a member, with the id that the assignees of a deal have. They follow the stage of a deal linked to this property, unless they are an assignee of it. Null when they see every deal of the agency.
    following_captor_id: Option<Uuid>,
    is_captor: bool,
    sees_everything: bool,
    can_edit: bool,
    can_change_captor: bool,
}

impl From<ListingDetails> for PropertyListingDto {
    fn from(listing: ListingDetails) -> Self {
        Self {
            belongs_to: listing.belongs_to.into(),
            captor: listing.captor.map(|name| PropertyAuthorDto { name }),
            following_captor_id: listing.following_captor_id,
            is_captor: listing.is_captor,
            sees_everything: listing.sees_everything,
            can_edit: listing.can_edit,
            can_change_captor: listing.can_change_captor,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the whole team of an agency reads of a property. It says nothing of the owner, the exact address, the private notes, the registry number, the files, the history and the rental. Areas as in PropertyDto"
)]
struct PropertyOverviewDto {
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    status: PropertyStatusDto,
    title: String,
    purpose: PropertyPurposeDto,
    category: PropertyCategoryDto,
    sale_price_cents: Option<i64>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    rent_cents: Option<i64>,
    guarantees: Vec<PropertyGuaranteeDto>,
    #[schema(format = Date)]
    available_from: Option<String>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<PropertyTaxPeriodDto>,
    monthly_total_cents: Option<i64>,
    private_area: Option<String>,
    total_area: Option<String>,
    total_area_unit: PropertyAreaUnitDto,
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
    description: Option<String>,
    listing: PropertyListingDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyOverviewResponse {
    data: PropertyOverviewDto,
}

impl From<GetPropertyOverviewResponse> for PropertyOverviewResponse {
    fn from(overview: GetPropertyOverviewResponse) -> Self {
        let property = overview.stored.property;
        let record = property.record();
        let data = record.data.clone();
        Self {
            data: PropertyOverviewDto {
                id: record.id,
                code: property.code(),
                status: record.status.into(),
                title: data.title(),
                monthly_total_cents: data.monthly_total_cents(),
                purpose: data.purpose.into(),
                category: data.category.into(),
                sale_price_cents: data.sale_price_cents,
                accepts_financing: data.accepts_financing,
                accepts_exchange: data.accepts_exchange,
                rent_cents: data.rent_cents,
                guarantees: data.guarantees.into_iter().map(Into::into).collect(),
                available_from: data.available_from.map(|date| date.to_string()),
                condominium_fee_cents: data.condominium_fee_cents,
                property_tax_cents: data.property_tax_cents,
                property_tax_period: data.property_tax_period.map(Into::into),
                private_area: shown_area(data.private_area),
                total_area: shown_area(data.total_area),
                total_area_unit: data.category.total_area_unit().into(),
                bedrooms: data.bedrooms,
                suites: data.suites,
                bathrooms: data.bathrooms,
                parking_spaces: data.parking_spaces,
                rooms: data.rooms,
                floors: data.floors,
                floor: data.floor,
                built_in: data.built_in,
                furnished: data.furnished,
                private_bathroom: data.private_bathroom,
                condominium_name: data.condominium_name,
                state: data.state,
                city: data.city,
                district: data.district,
                description: data.description,
                listing: overview.listing.into(),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyResponse {
    data: PropertyDto,
}

impl From<PropertyDetails> for PropertyResponse {
    fn from(details: PropertyDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertySummaryDto {
    /// The first photo that is ready.
    cover: Option<PropertyPhotoDto>,
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    status: PropertyStatusDto,
    title: String,
    purpose: PropertyPurposeDto,
    category: PropertyCategoryDto,
    state: String,
    city: String,
    district: String,
    sale_price_cents: Option<i64>,
    rent_cents: Option<i64>,
    private_area: Option<String>,
    total_area: Option<String>,
    total_area_unit: PropertyAreaUnitDto,
    bedrooms: Option<i16>,
    rooms: Option<i16>,
    parking_spaces: Option<i16>,
    monthly_total_cents: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
    /// Left out in an individual account.
    #[serde(skip_serializing_if = "Option::is_none")]
    listing: Option<PropertyListingDto>,
    /// Another property has the same whole address or registry number. Only for the owner and the admins of an agency.
    #[serde(skip_serializing_if = "Option::is_none")]
    may_be_repeated: Option<bool>,
    /// It arrived from an agency, and nobody marked it as seen.
    is_new_arrival: bool,
}

/// data is null when the property did not arrive from an agency.
#[derive(Serialize, ToSchema)]
pub struct PropertyArrivalResponse {
    #[schema(required = true)]
    data: Option<PropertyArrivalDto>,
}

/// A property that came with the broker from an agency, which is never named.
#[derive(Serialize, ToSchema)]
struct PropertyArrivalDto {
    #[serde(with = "time::serde::rfc3339")]
    arrived_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    reviewed_at: Option<OffsetDateTime>,
    /// What happened to the authorization that was in force: it ended with the departure, because it was given to the agency, or it still runs, because it was given to the captor.
    #[schema(required = true)]
    authorization: Option<ArrivedAuthorizationDto>,
    /// The files that did not come, without their names.
    missing_files_count: usize,
    /// The kind of each one: authorization, or the kind of a file of a rental.
    missing_files: Vec<String>,
    /// A rental came without the data of one of its people, whatever the reason.
    has_rental_without_party: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ArrivedAuthorizationDto {
    EndedWithDeparture,
    GivenToCaptor,
}

impl From<Option<ArrivalToReview>> for PropertyArrivalResponse {
    fn from(arrival: Option<ArrivalToReview>) -> Self {
        let data = arrival.map(|arrival| PropertyArrivalDto {
            arrived_at: arrival.arrived_at,
            reviewed_at: arrival.reviewed_at,
            authorization: arrival.authorization.map(|state| match state {
                ArrivedAuthorization::EndedWithDeparture => {
                    ArrivedAuthorizationDto::EndedWithDeparture
                }
                ArrivedAuthorization::GivenToCaptor => ArrivedAuthorizationDto::GivenToCaptor,
            }),
            missing_files_count: arrival.missing_files.len(),
            missing_files: arrival.missing_files,
            has_rental_without_party: arrival.has_rental_without_party,
        });
        Self { data }
    }
}

pub type WithCover = (ListedProperty, Option<PhotoView>);

impl From<WithCover> for PropertySummaryDto {
    fn from((line, cover): WithCover) -> Self {
        let stored = line.stored;
        let record = stored.property.record();
        let data = record.data.clone();
        Self {
            cover: cover.map(Into::into),
            listing: line.listing.map(Into::into),
            may_be_repeated: line.may_be_repeated,
            is_new_arrival: line.is_new_arrival,
            id: record.id,
            code: stored.property.code(),
            status: record.status.into(),
            monthly_total_cents: data.monthly_total_cents(),
            updated_at: stored.updated_at,
            title: data.title(),
            purpose: data.purpose.into(),
            category: data.category.into(),
            state: data.state,
            city: data.city,
            district: data.district,
            sale_price_cents: data.sale_price_cents,
            rent_cents: data.rent_cents,
            private_area: shown_area(data.private_area),
            total_area: shown_area(data.total_area),
            total_area_unit: data.category.total_area_unit().into(),
            bedrooms: data.bedrooms,
            rooms: data.rooms,
            parking_spaces: data.parking_spaces,
        }
    }
}

macro_rules! page_response {
    ($response:ident { $item:ident: $dto:ident }) => {
        #[derive(Serialize, ToSchema)]
        pub struct $response {
            data: Vec<$dto>,
            meta: PageMeta,
        }

        impl $response {
            pub fn new(items: Vec<$item>, meta: PageMeta) -> Self {
                Self {
                    data: items.into_iter().map(Into::into).collect(),
                    meta,
                }
            }
        }
    };
}

type Named<T> = (T, Option<String>);
type NamedRemoved = Named<RemovedProperty>;
type NamedPrice = Named<PricedLine>;
type NamedHistory = Named<HistoryLine>;

page_response!(PropertyListResponse {
    WithCover: PropertySummaryDto
});
page_response!(RemovedPropertyListResponse {
    NamedRemoved: RemovedPropertyDto
});
page_response!(PropertyPriceChangeListResponse {
    NamedPrice: PropertyPriceChangeDto
});
page_response!(PropertyHistoryListResponse {
    NamedHistory: PropertyHistoryDto
});

#[derive(Serialize, ToSchema)]
pub struct PropertyAuthorDto {
    pub name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "removed_by is null when the person left the account")]
pub struct RemovedPropertyDto {
    id: Uuid,
    code: String,
    title: String,
    district: String,
    city: String,
    #[serde(with = "time::serde::rfc3339")]
    removed_at: OffsetDateTime,
    removed_by: Option<PropertyAuthorDto>,
}

impl From<NamedRemoved> for RemovedPropertyDto {
    fn from((property, name): NamedRemoved) -> Self {
        Self {
            id: property.id,
            code: property.code,
            title: property.title,
            district: property.district,
            city: property.city,
            removed_at: property.removed_at,
            removed_by: name.map(|name| PropertyAuthorDto { name }),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Without from_cents the price was informed, without to_cents it was taken out. Without both, somebody else changed it before the property arrived"
)]
struct PropertyPriceDto {
    kind: PropertyPriceKindDto,
    from_cents: Option<i64>,
    to_cents: Option<i64>,
}

impl From<PriceChange> for PropertyPriceDto {
    fn from(price: PriceChange) -> Self {
        Self {
            kind: price.kind.into(),
            from_cents: price.from_cents,
            to_cents: price.to_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "changed_by is null when the person left the account, or when it was before the property arrived"
)]
pub struct PropertyPriceChangeDto {
    #[serde(flatten)]
    price: PropertyPriceDto,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

impl From<NamedPrice> for PropertyPriceChangeDto {
    fn from((line, name): NamedPrice) -> Self {
        Self {
            price: line.price.into(),
            changed_by: name.map(|name| PropertyAuthorDto { name }),
            changed_at: line.changed_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyHistoryKindDto {
    Registered,
    Updated,
    PriceChanged,
    StatusChanged,
    Removed,
    Restored,
    Arrived,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "price comes only with price_changed, from_status and to_status with status_changed, sections with updated. changed_by is null when the person left the account, or when the property changed because its owner was anonymized, or when it was before the property arrived. What somebody else changed before it arrived has no statuses, and sections is empty"
)]
pub struct PropertyHistoryDto {
    kind: PropertyHistoryKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<PropertyPriceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from_status: Option<PropertyStatusDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_status: Option<PropertyStatusDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sections: Option<Vec<PropertySectionDto>>,
    /// Why who referred the property changed or was removed. Left out for who does not see all of those people.
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

impl From<NamedHistory> for PropertyHistoryDto {
    fn from((line, name): NamedHistory) -> Self {
        let mut history = Self {
            kind: PropertyHistoryKindDto::Registered,
            price: None,
            from_status: None,
            to_status: None,
            sections: None,
            reason: line.reason.map(|reason| reason.text),
            changed_by: name.map(|name| PropertyAuthorDto { name }),
            changed_at: line.changed_at,
        };
        history.kind = match line.event {
            HistoryEvent::Registered => PropertyHistoryKindDto::Registered,
            HistoryEvent::Removed => PropertyHistoryKindDto::Removed,
            HistoryEvent::Restored => PropertyHistoryKindDto::Restored,
            HistoryEvent::Arrived => PropertyHistoryKindDto::Arrived,
            HistoryEvent::PriceChanged(price) => {
                history.price = Some(price.into());
                PropertyHistoryKindDto::PriceChanged
            }
            HistoryEvent::StatusChanged { from, to } => {
                history.from_status = from.map(Into::into);
                history.to_status = to.map(Into::into);
                PropertyHistoryKindDto::StatusChanged
            }
            HistoryEvent::Updated(sections) => {
                history.sections = Some(sections.into_iter().map(Into::into).collect());
                PropertyHistoryKindDto::Updated
            }
        };
        history
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyPlaceDto {
    #[schema(example = "GO")]
    state: String,
    city: String,
    districts: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyPlacesResponse {
    data: Vec<PropertyPlaceDto>,
}

impl From<Vec<StatePlaces>> for PropertyPlacesResponse {
    fn from(places: Vec<StatePlaces>) -> Self {
        let places = places.into_iter().map(|place| PropertyPlaceDto {
            state: place.state,
            city: place.city,
            districts: place.districts,
        });
        Self {
            data: places.collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyCaptorDto {
    member_id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyCaptorListResponse {
    data: Vec<PropertyCaptorDto>,
}

impl From<Vec<Captor>> for PropertyCaptorListResponse {
    fn from(captors: Vec<Captor>) -> Self {
        let captors = captors.into_iter().map(|captor| PropertyCaptorDto {
            member_id: captor.member_id,
            name: captor.name,
        });
        Self {
            data: captors.collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyMatchReasonDto {
    Address,
}

#[derive(Serialize, ToSchema)]
struct RepeatedPropertyDto {
    id: Uuid,
    #[schema(example = "IM-0017")]
    code: String,
    title: String,
    district: String,
}

impl From<AddressMatch> for RepeatedPropertyDto {
    fn from(found: AddressMatch) -> Self {
        Self {
            id: found.id,
            code: found.code,
            title: found.title,
            district: found.district,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyMatchDto {
    id: Uuid,
    code: String,
    title: String,
    district: String,
    reason: PropertyMatchReasonDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyMatchListResponse {
    data: Vec<PropertyMatchDto>,
}

impl From<Vec<AddressMatch>> for PropertyMatchListResponse {
    fn from(matches: Vec<AddressMatch>) -> Self {
        let matches = matches.into_iter().map(|found| PropertyMatchDto {
            id: found.id,
            code: found.code,
            title: found.title,
            district: found.district,
            reason: PropertyMatchReasonDto::Address,
        });
        Self {
            data: matches.collect(),
        }
    }
}
