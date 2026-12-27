use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::PageMeta;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{
    ContactExport, DealUnit, Exported, ExportedActivity, ExportedAuthorization, ExportedDeal,
    ExportedErasureRequest, ExportedFollowUp, ExportedMadeReferral, ExportedOwnershipRequest,
    ExportedPreviousContact, ExportedProperty, ExportedPropertyDocument, ExportedPropertyPhoto,
    ExportedPropertyReferral, ExportedRental, ExportedRentalFile, ExportedRentalMonth,
    ExportedRentalTransfer, ExportedTenantReceipt, KeptByRental, KeptPropertyFile,
    KeptPropertyPhotos, KeptValue, OwnedProperty, PendingRental, PersonRental, PersonRentalFile,
    PropertyAuthorizations,
};
use crate::application::usecases::privacy::list_removed::ListRemovedContactsResponse;
use crate::application::usecases::privacy::preview_anonymization::PreviewAnonymizationResponse;
use crate::application::usecases::privacy::preview_restoration::PreviewRestorationResponse;
use crate::enterprise::entities::{Contact, DealEnding, ErasureTarget};
use crate::infra::http::activity::dto::{DealLinkDto, ProposalDto};
use crate::infra::http::contact::dto::{ContactDocumentTypeDto, LabelTagDto, RevealableFieldDto};
use crate::infra::http::contact_document::dto::ContactDocumentDto;
use crate::infra::http::lead::LeadDto;
use crate::infra::http::lead_form::dto::ContactConsentDto;
use crate::infra::http::options::{
    ContactProfileDto, ContactTypeDto, DataBlockDto, ErasureStatusDto, FunnelKindDto,
    LeadSourceDto, LegalBasisDto, LossReasonDto, MaritalStatusDto, OwnershipDto, PartyRoleDto,
    PropertyUseDto, RequestStatusDto, iso_date,
};
use crate::infra::http::property_match::dto::PropertySearchDto;
use crate::infra::http::referral::dto::ReferralStateDto;
use crate::infra::http::stage::rental;

#[derive(Deserialize, ToSchema)]
#[schema(description = "The versions are the ones shown in the comparison")]
pub struct MergeContactsBody {
    pub version: i64,
    pub other_id: Uuid,
    pub other_version: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "different: what both have and is not equal, never the value nor its ending"
)]
pub struct MergeComparisonDto {
    pub different: Vec<RevealableFieldDto>,
}

#[derive(Serialize, ToSchema)]
pub struct MergeComparisonResponse {
    pub data: MergeComparisonDto,
}

#[derive(Serialize, ToSchema)]
pub struct MergedContactDto {
    pub id: Uuid,
    pub version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct MergedContactResponse {
    pub data: MergedContactDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "deal comes only with the code opposite_sides; every other 422 has the usual shape"
)]
pub struct MergeContactsErrorBody {
    error: MergeContactsErrorDetail,
}

#[derive(Serialize, ToSchema)]
struct MergeContactsErrorDetail {
    #[schema(example = "opposite_sides")]
    code: &'static str,
    message: &'static str,
    field: Option<String>,
    #[schema(required = false)]
    deal: DealLinkDto,
}

impl MergeContactsErrorBody {
    pub fn opposite_sides(deal: DealLinkDto) -> Self {
        Self {
            error: MergeContactsErrorDetail {
                code: "opposite_sides",
                message: "Os dois estão no mesmo negócio, um comprando e outro vendendo. \
                          Ajuste os participantes antes de unir.",
                field: None,
                deal,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The name of the contact, typed to confirm. Case, accents and repeated spaces do not matter"
)]
pub struct AnonymizeContactBody {
    #[serde(default)]
    #[schema(required = true)]
    pub name: String,
    /// The ids of the properties that the preview showed with has_other_owners false. Without it, a customer who is the only owner of any answers 409 conflict.
    #[serde(default)]
    pub erased_property_ids: Vec<Uuid>,
    /// The ids of every line of erased_property_authorizations, as the preview showed them. Without it, a customer with any authorization to erase answers 409 conflict.
    #[serde(default)]
    pub erased_authorization_ids: Vec<Uuid>,
    /// The ids of every line of erased_rental_files, as the preview showed them. Without it, a customer with any file of a rental to erase answers 409 conflict.
    #[serde(default)]
    pub erased_rental_file_ids: Vec<Uuid>,
    /// The ids of every line of leaving_units, as the preview showed them. Without it, a customer whose deal leaves any unit answers 409 conflict.
    #[serde(default)]
    pub leaving_unit_ids: Vec<Uuid>,
    /// The reservation_ids of every line of leaving_units.
    #[serde(default)]
    pub leaving_reservation_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "closed_on, allowed_on, as_owner and of_rental come only with the code retention_period; every other 409 has the usual shape"
)]
pub struct AnonymizeContactErrorBody {
    error: AnonymizeContactErrorDetail,
}

#[derive(Serialize, ToSchema)]
struct AnonymizeContactErrorDetail {
    #[schema(example = "retention_period")]
    code: &'static str,
    message: &'static str,
    field: Option<String>,
    #[serde(with = "iso_date")]
    #[schema(required = false)]
    closed_on: Date,
    #[serde(with = "iso_date")]
    #[schema(required = false)]
    allowed_on: Date,
    /// The deal was of a property that was theirs, who may not have been in it.
    #[schema(required = false)]
    as_owner: bool,
    /// What holds the data is a rental that ended, and closed_on is its end.
    #[schema(required = false)]
    of_rental: bool,
}

impl AnonymizeContactErrorBody {
    pub fn retained([closed_on, allowed_on]: [Date; 2], as_owner: bool, of_rental: bool) -> Self {
        Self {
            error: AnonymizeContactErrorDetail {
                code: "retention_period",
                message: match of_rental {
                    true => {
                        "Este cliente estava em uma locação encerrada e os dados ainda precisam ser guardados."
                    }
                    false => {
                        "Este cliente participou de um negócio fechado e os dados ainda precisam ser guardados."
                    }
                },
                field: None,
                closed_on,
                allowed_on,
                as_owner,
                of_rental,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A live deal keeps its description, contract link, checklist, comments and files. With is_removed they are all erased, even what speaks of the other person"
)]
struct SharedDealDto {
    id: Uuid,
    property_title: Option<String>,
    is_removed: bool,
    /// The deal left the agency with its broker: its page does not open.
    has_left: bool,
}

#[derive(Serialize, ToSchema)]
pub(in crate::infra::http) struct OwnedPropertyDto {
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    is_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    has_other_owners: bool,
}

impl From<OwnedProperty> for OwnedPropertyDto {
    fn from(property: OwnedProperty) -> Self {
        Self {
            id: property.id,
            code: property.code,
            title: property.title,
            is_removed: property.is_removed,
            has_left: property.has_left,
            has_other_owners: property.has_other_owners,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SamePersonDto {
    id: Uuid,
    name: String,
    /// It has no page: it is in the list of the removed ones.
    is_removed: bool,
}

/// Of the page of a departure of this person: `POST /departures/{departure_id}/customers/{contact_id}/requests`.
#[derive(Serialize, ToSchema)]
struct ArrivedFromDto {
    departure_id: Uuid,
    contact_id: Uuid,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "kind is registry_record, property_tax, floor_plan, other or authorization, which is the signed file. id is the one of the document or of the authorization. is_removed: the property was, and the file only opens after it is restored"
)]
pub(in crate::infra::http) struct KeptPropertyFileDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    kind: String,
    id: Uuid,
    file_name: String,
}

impl From<KeptPropertyFile> for KeptPropertyFileDto {
    fn from(file: KeptPropertyFile) -> Self {
        Self {
            property_id: file.property_id,
            code: file.code,
            is_removed: file.is_removed,
            has_left: file.has_left,
            kind: file.kind,
            id: file.id,
            file_name: file.file_name,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(in crate::infra::http) struct KeptPropertyPhotosDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    count: i64,
}

impl From<KeptPropertyPhotos> for KeptPropertyPhotosDto {
    fn from(photos: KeptPropertyPhotos) -> Self {
        Self {
            property_id: photos.property_id,
            code: photos.code,
            is_removed: photos.is_removed,
            has_left: photos.has_left,
            count: photos.count,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "signed_files: how many of them have the signed file")]
pub(in crate::infra::http) struct PropertyAuthorizationCountDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    count: usize,
    signed_files: i64,
}

impl From<PropertyAuthorizations> for PropertyAuthorizationCountDto {
    fn from(given: PropertyAuthorizations) -> Self {
        Self {
            property_id: given.property_id,
            code: given.code,
            is_removed: given.is_removed,
            has_left: given.has_left,
            count: given.ids.len(),
            signed_files: given.signed_files,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "signed_files: how many of them have the signed file. ids: what anonymizeContact takes back in erased_authorization_ids"
)]
pub(in crate::infra::http) struct ErasedPropertyAuthorizationsDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    count: usize,
    signed_files: i64,
    ids: Vec<Uuid>,
}

impl From<PropertyAuthorizations> for ErasedPropertyAuthorizationsDto {
    fn from(given: PropertyAuthorizations) -> Self {
        Self {
            property_id: given.property_id,
            code: given.code,
            is_removed: given.is_removed,
            has_left: given.has_left,
            count: given.ids.len(),
            signed_files: given.signed_files,
            ids: given.ids,
        }
    }
}

/// Nothing about the other parties. ends_on is null without an end, and ended_on and allowed_on while it is in force.
#[derive(Serialize, ToSchema)]
struct HoldingRentalDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    /// The page of the property does not open.
    is_property_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    /// In force, with the end gone by: somebody has to say whether it was renewed, goes on or ended.
    has_end_passed: bool,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    ends_on: Option<Date>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    ended_on: Option<Date>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    allowed_on: Option<Date>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum RentalFileKindDto {
    Contract,
    Inspection,
}

/// Without the name of the file, which may have the one of another party.
#[derive(Serialize, ToSchema)]
pub(in crate::infra::http) struct ErasedRentalFileDto {
    id: Uuid,
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_property_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    kind: RentalFileKindDto,
    #[serde(with = "time::serde::rfc3339")]
    sent_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
struct PendingRentalDto {
    /// False: the customer is only the owner of today, the property is emptied with them, and the money is of an older rental. Say it without naming anybody.
    is_party: bool,
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_property_removed: bool,
    /// The property left the agency with its broker: its page does not open.
    has_left: bool,
    has_money_to_transfer: bool,
    has_excess_to_return: bool,
}

impl From<PendingRental> for PendingRentalDto {
    fn from(rental: PendingRental) -> Self {
        Self {
            is_party: rental.is_party,
            property_id: rental.property_id,
            code: rental.code,
            is_property_removed: rental.is_property_removed,
            has_left: rental.has_left,
            has_money_to_transfer: rental.has_money_to_transfer,
            has_excess_to_return: rental.has_excess_to_return,
        }
    }
}

impl HoldingRentalDto {
    fn new(rental: PersonRental, today: Date) -> Self {
        Self {
            has_end_passed: rental.has_end_passed(today),
            allowed_on: rental.allowed_on(),
            property_id: rental.property_id,
            code: rental.code,
            is_property_removed: rental.is_property_removed,
            has_left: rental.has_left,
            ends_on: rental.ends_on,
            ended_on: rental.ended_on,
        }
    }
}

impl From<PersonRentalFile> for ErasedRentalFileDto {
    fn from(file: PersonRentalFile) -> Self {
        Self {
            id: file.id,
            property_id: file.property_id,
            code: file.code,
            is_property_removed: file.is_property_removed,
            has_left: file.has_left,
            kind: match file.kind.as_str() {
                "contract" => RentalFileKindDto::Contract,
                _ => RentalFileKindDto::Inspection,
            },
            sent_at: file.sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Of a development. The deals erased with the customer leave it, with every reservation of theirs, open or closed; the unit, its situation and its dates stay"
)]
pub struct LeavingUnitDto {
    id: Uuid,
    block: Option<String>,
    number: String,
    development_name: String,
    reservation_ids: Vec<Uuid>,
}

impl From<DealUnit> for LeavingUnitDto {
    fn from(unit: DealUnit) -> Self {
        Self {
            id: unit.id,
            block: unit.block,
            number: unit.number,
            development_name: unit.development_name,
            reservation_ids: unit.reservations.into_iter().map(|one| one.id).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AnonymizationPreviewDto {
    /// The rentals that do not let the customer be erased today, in force or ended less than 5 years ago: the ones they are in, and the ones they left after receiving a transfer.
    rentals: Vec<HoldingRentalDto>,
    /// The signed contracts and the inspections of rentals that ended 5 years ago or more: they have the documents of every party, so the first one to be erased takes them, also when they had left the contract after receiving a transfer.
    erased_rental_files: Vec<ErasedRentalFileDto>,
    /// The units that lose the deals of the customer.
    leaving_units: Vec<LeavingUnitDto>,
    /// The rentals with money to transfer to a landlord, or to return to the tenant, where nothing more can be recorded after erasing. It refuses nothing. Null without customer:document: the page says nothing about money.
    rentals_with_money: Option<Vec<PendingRentalDto>>,
    deals_with_other_people: Vec<SharedDealDto>,
    /// What the person owns, removed ones too. Without other owners it is erased, except code, purpose, category, city, status and prices. With other owners it stays, and its texts have to be reviewed by hand.
    properties: Vec<OwnedPropertyDto>,
    /// Other records with the same CPF or CNPJ, at most 20. They are not erased together.
    same_person: Vec<SamePersonDto>,
    /// Every file that stays, of their properties and of the ones they gave an authorization for. They have to be reviewed by hand. An authorization that nobody else gave is erased with its file.
    kept_property_files: Vec<KeptPropertyFileDto>,
    /// How many photos stay in each of the same properties. Only the ones that have any.
    kept_property_photos: Vec<KeptPropertyPhotosDto>,
    /// The authorizations that the person gave with somebody else, by property. They stay, without the person. Never one of erased_property_authorizations.
    kept_property_authorizations: Vec<PropertyAuthorizationCountDto>,
    /// The authorizations that only the person gave, by property, also of the ones they do not own any more. They are erased, with the signed files.
    erased_property_authorizations: Vec<ErasedPropertyAuthorizationsDto>,
    /// Photos or files of a property that only the person owns are still on the way from the agency this person left, and are erased too.
    erases_waiting_files: bool,
    /// Anonymizing is refused before this day: a rental that ended less than 5 years ago, of a property still on the way from the agency this person left. Null without one, and with waits_for_rental.
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    kept_until: Option<Date>,
    /// Anonymizing is refused, without a day to say: the customer is in the rental in force of a property still on the way.
    waits_for_rental: bool,
    /// The last day to contest a request made today, for the whole customer or one item. Null when erasing needs no request.
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    contest_until: Option<Date>,
    /// In the individual account, where a customer who arrived came from. When the customer asked the agency too, send each one a request before anonymizing; without it the agency is told nothing. Empty for any other customer, and while a closed deal does not let this one be erased. It does not say whether the agency still has a copy.
    arrived_from: Vec<ArrivedFromDto>,
}

#[derive(Serialize, ToSchema)]
pub struct AnonymizationPreviewResponse {
    data: AnonymizationPreviewDto,
}

impl From<PreviewAnonymizationResponse> for AnonymizationPreviewResponse {
    fn from(preview: PreviewAnonymizationResponse) -> Self {
        let deals_with_other_people = preview
            .deals
            .into_iter()
            .map(|deal| SharedDealDto {
                id: deal.id,
                property_title: deal.property_title,
                is_removed: deal.is_removed,
                has_left: deal.has_left,
            })
            .collect();
        let same_person = preview.same_person.into_iter().map(|other| SamePersonDto {
            id: other.id,
            name: other.name,
            is_removed: other.is_removed,
        });
        let arrived_from = preview.arrived_from.into_iter().map(|from| ArrivedFromDto {
            departure_id: from.departure_id,
            contact_id: from.contact_id,
        });
        let kept_on_the_way = preview.in_properties.kept_on_the_way;
        let today = preview.today;
        let rentals = preview.rentals.into_iter();
        let rentals = rentals.map(|rental| HoldingRentalDto::new(rental, today));
        let rental_files = preview.in_properties.rental_files.into_iter();
        let pending = preview.in_properties.pending_rentals.into_iter();
        Self {
            data: AnonymizationPreviewDto {
                rentals: rentals.collect(),
                erased_rental_files: rental_files.map(Into::into).collect(),
                leaving_units: preview
                    .in_properties
                    .leaving_units
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                rentals_with_money: preview
                    .reads_documents
                    .then(|| pending.map(Into::into).collect()),
                deals_with_other_people,
                properties: preview.properties.into_iter().map(Into::into).collect(),
                same_person: same_person.collect(),
                kept_property_files: preview
                    .in_properties
                    .kept_files
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                kept_property_photos: preview
                    .in_properties
                    .kept_photos
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                kept_property_authorizations: preview
                    .in_properties
                    .kept_authorizations
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                erased_property_authorizations: preview
                    .in_properties
                    .erased_authorizations
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                erases_waiting_files: preview.in_properties.erases_waiting_files,
                kept_until: kept_on_the_way.and_then(KeptByRental::until),
                waits_for_rental: kept_on_the_way == Some(KeptByRental::InForce),
                contest_until: preview.contest_until,
                arrived_from: arrived_from.collect(),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedDto<T> {
    #[serde(flatten)]
    item: T,
    is_removed: bool,
}

fn exported<T, D>(items: Vec<Exported<T>>, dto: impl Fn(T) -> D) -> Vec<ExportedDto<D>> {
    items
        .into_iter()
        .map(|exported| ExportedDto {
            item: dto(exported.item),
            is_removed: exported.is_removed,
        })
        .collect()
}

#[derive(Serialize, ToSchema)]
struct ExportedDocumentDto {
    r#type: ContactDocumentTypeDto,
    number: String,
}

#[derive(Serialize, ToSchema)]
struct ExportedContactDto {
    id: Uuid,
    contact_type: ContactTypeDto,
    name: String,
    whatsapp: String,
    email: Option<String>,
    document: Option<ExportedDocumentDto>,
    rg: Option<String>,
    rg_issuer: Option<String>,
    #[serde(with = "iso_date::option")]
    birth_date: Option<Date>,
    marital_status: Option<MaritalStatusDto>,
    profession: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    profiles: Vec<ContactProfileDto>,
    notes: Option<String>,
    #[serde(with = "iso_date")]
    first_contact_on: Date,
    source: Option<LeadSourceDto>,
    legal_basis: LegalBasisDto,
    external_reference: Option<String>,
}

impl From<Contact> for ExportedContactDto {
    fn from(contact: Contact) -> Self {
        let data = contact.data().clone();
        Self {
            id: contact.id(),
            contact_type: data.contact_type.into(),
            name: data.name,
            whatsapp: data.whatsapp.as_e164().to_string(),
            email: data.email.map(|email| email.address().to_string()),
            document: data.document.map(|document| ExportedDocumentDto {
                r#type: document.document_type().into(),
                number: document.number().to_string(),
            }),
            rg: data.rg.map(|rg| rg.number().to_string()),
            rg_issuer: data.rg_issuer,
            birth_date: data.birth_date,
            marital_status: data.marital_status.map(Into::into),
            profession: data.profession,
            zip_code: data.address.zip_code,
            street: data.address.street,
            number: data.address.number,
            complement: data.address.complement,
            district: data.address.district,
            city: data.address.city,
            state: data.address.state,
            profiles: data.profiles.into_iter().map(Into::into).collect(),
            notes: data.notes,
            first_contact_on: data.first_contact_on,
            source: data.source.map(Into::into),
            legal_basis: data.legal_basis.into(),
            external_reference: data.external_reference,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedChecklistItemDto {
    text: String,
    done: bool,
}

#[derive(Serialize, ToSchema)]
struct ExportedUnitDto {
    development: String,
    block: Option<String>,
    number: String,
    /// Only the ones of this deal, closed ones too.
    reservations: Vec<ExportedReservationDto>,
}

#[derive(Serialize, ToSchema)]
struct ExportedReservationDto {
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    ends_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    closed_at: Option<OffsetDateTime>,
    /// released or sold. Null while it is open.
    closed_as: Option<String>,
}

impl From<DealUnit> for ExportedUnitDto {
    fn from(unit: DealUnit) -> Self {
        let reservations = unit.reservations.into_iter();
        let reservations = reservations.map(|one| ExportedReservationDto {
            created_at: one.created_at,
            ends_at: one.ends_at,
            closed_at: one.closed_at,
            closed_as: one.closed_as,
        });
        Self {
            development: unit.development_name,
            block: unit.block,
            number: unit.number,
            reservations: reservations.collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "With another person in the deal, loss_reason, description, contract_url, external_reference and checklist are left out, because they may speak of that person"
)]
struct ExportedDealDto {
    id: Uuid,
    role: Option<PartyRoleDto>,
    stage: String,
    /// Only when it is of the rental funnel, and then value_cents is the rent of a month.
    #[serde(skip_serializing_if = "Option::is_none")]
    funnel: Option<FunnelKindDto>,
    property_title: Option<String>,
    development: Option<String>,
    /// Of the registered development, as it is now. Null when the deal is not linked to one.
    developer: Option<String>,
    floor_plan: Option<String>,
    /// Of developments: the linked one, and every one that this deal reserved.
    units: Vec<ExportedUnitDto>,
    property_use: Option<PropertyUseDto>,
    property_type: Option<String>,
    value_cents: Option<i64>,
    #[serde(with = "iso_date::option")]
    due_on: Option<Date>,
    #[serde(with = "iso_date::option")]
    closed_on: Option<Date>,
    loss_reason: Option<LossReasonDto>,
    has_other_people: bool,
    description: Option<String>,
    contract_url: Option<String>,
    external_reference: Option<String>,
    checklist: Vec<ExportedDto<ExportedChecklistItemDto>>,
}

impl ExportedDealDto {
    fn new(contact_id: Uuid, exported: ExportedDeal) -> Self {
        let deal = exported.deal.data().clone();
        let own = |text: Option<String>| text.filter(|_| exported.is_only_person);
        let loss_reason = match deal.ending {
            Some(DealEnding::Lost(reason)) if exported.is_only_person => Some(reason.into()),
            _ => None,
        };
        let mut parties = deal.parties.iter();
        Self {
            id: exported.deal.id(),
            role: parties
                .find(|party| party.contact_id == contact_id)
                .map(|party| party.role.into()),
            stage: exported.stage,
            funnel: rental(exported.funnel),
            property_title: deal.property.title,
            development: deal.property.development,
            developer: exported.developer,
            floor_plan: deal.property.floor_plan,
            units: exported.units.into_iter().map(Into::into).collect(),
            property_use: deal.property.property_use.map(Into::into),
            property_type: deal.property.property_type,
            value_cents: deal.value_cents,
            due_on: deal.due_on,
            closed_on: exported.deal.closing().map(|closing| closing.closed_on),
            loss_reason,
            has_other_people: !exported.is_only_person,
            description: own(deal.description),
            contract_url: own(deal.contract_url),
            external_reference: own(deal.external_reference),
            checklist: self::exported(exported.checklist, |(text, done)| {
                ExportedChecklistItemDto { text, done }
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedActivityDto {
    #[schema(example = "visit")]
    kind: String,
    deal_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    text: Option<String>,
    amount_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proposal: Option<ProposalDto>,
}

impl From<ExportedActivity> for ExportedActivityDto {
    fn from(activity: ExportedActivity) -> Self {
        Self {
            kind: activity.kind,
            deal_id: activity.deal_id,
            occurred_at: activity.occurred_at,
            text: activity.text,
            amount_cents: activity.amount_cents,
            proposal: activity.proposal.map(Into::into),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedFollowUpDto {
    action: String,
    deal_id: Option<Uuid>,
    #[serde(with = "iso_date")]
    due_on: Date,
    #[schema(example = "14:30")]
    due_time: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    completed_at: Option<OffsetDateTime>,
    is_visit: bool,
    note: Option<String>,
}

impl From<ExportedFollowUp> for ExportedFollowUpDto {
    fn from(follow_up: ExportedFollowUp) -> Self {
        Self {
            action: follow_up.action,
            deal_id: follow_up.deal_id,
            due_on: follow_up.due_on,
            due_time: follow_up
                .due_time
                .map(|time| format!("{:02}:{:02}", time.hour(), time.minute())),
            completed_at: follow_up.completed_at,
            is_visit: follow_up.is_visit,
            note: follow_up.note,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "merged_contacts is what was left of the records of this person that were merged into this one. is_removed marks what was removed from the screens and is still stored; the name of a removed file is empty. files are opened with revealContactDocument"
)]
pub struct ContactExportDto {
    contact: ExportedContactDto,
    merged_contacts: Vec<ExportedContactDto>,
    labels: Vec<ExportedDto<LabelTagDto>>,
    leads: Vec<ExportedDto<LeadDto>>,
    consents: Vec<ContactConsentDto>,
    deals: Vec<ExportedDto<ExportedDealDto>>,
    activities: Vec<ExportedDto<ExportedActivityDto>>,
    follow_ups: Vec<ExportedDto<ExportedFollowUpDto>>,
    files: Vec<ExportedDto<ContactDocumentDto>>,
    /// How many of files are still stored with a removed deal: they cannot be opened.
    files_of_removed_deals: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    kept_values: Vec<KeptValueDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    ownership_requests: Vec<ExportedOwnershipRequestDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    erasure_requests: Vec<ExportedErasureRequestDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    previous_contacts: Vec<ExportedPreviousContactDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    properties: Vec<ExportedDto<ExportedPropertyDto>>,
    /// The closings of a deal about a property that was theirs at the time, which keep the data for 5 years.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    closings_as_owner: Vec<ExportedOwnerClosingDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    property_authorizations: Vec<ExportedDto<ExportedAuthorizationDto>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    rentals: Vec<ExportedDto<ExportedRentalDto>>,
    /// Every transfer of a rent made to the person, also of a rental that they left.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    rental_transfers: Vec<ExportedDto<ExportedRentalTransferDto>>,
    /// Somebody referred the person, and the account knows who. The name is not here: who asks for it is answered by the account.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    referral: Option<ExportedReferralDto>,
    /// The customers that the person referred, without their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    referrals_made: Vec<ExportedMadeReferralDto>,
    /// Somebody referred a property of the person. The name is not here, as in referral.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    property_referrals: Vec<ExportedPropertyReferralDto>,
    /// The properties that the person referred, without saying which.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    property_referrals_made: Vec<ExportedMadeReferralDto>,
    /// What the person looks for, as it was written down.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    property_search: Option<PropertySearchDto>,
}

#[derive(Serialize, ToSchema)]
struct ExportedPropertyReferralDto {
    #[schema(example = "IM-0042")]
    property_code: String,
    /// Null when the referral was removed, and only the reasons are left.
    #[serde(with = "time::serde::rfc3339::option")]
    recorded_at: Option<OffsetDateTime>,
    note: Option<String>,
    invalid_reason: Option<String>,
    /// Why who referred it changed, or why it was removed.
    change_reasons: Vec<String>,
}

impl From<ExportedPropertyReferral> for ExportedPropertyReferralDto {
    fn from(referral: ExportedPropertyReferral) -> Self {
        Self {
            property_code: referral.property_code,
            recorded_at: referral.recorded_at,
            note: referral.note,
            invalid_reason: referral.invalid_reason,
            change_reasons: referral.changes,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedReferralDto {
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    note: Option<String>,
    invalid_reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct ExportedMadeReferralDto {
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    state: ReferralStateDto,
}

impl From<ExportedMadeReferral> for ExportedMadeReferralDto {
    fn from(referral: ExportedMadeReferral) -> Self {
        Self {
            recorded_at: referral.recorded_at,
            state: referral.state.into(),
        }
    }
}

/// month is the one of the rent, and transferred_on the day of the transfer.
#[derive(Serialize, ToSchema)]
struct ExportedRentalTransferDto {
    #[schema(example = "IM-0042")]
    property_code: String,
    #[schema(example = "2027-02")]
    month: String,
    #[serde(with = "iso_date")]
    transferred_on: Date,
    amount_cents: i64,
}

impl From<ExportedRentalTransfer> for ExportedRentalTransferDto {
    fn from(transfer: ExportedRentalTransfer) -> Self {
        Self {
            property_code: transfer.property_code,
            month: transfer.month,
            transferred_on: transfer.transferred_on,
            amount_cents: transfer.amount_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedTenantReceiptDto {
    #[serde(with = "iso_date")]
    received_on: Date,
    amount_cents: i64,
    late_charges_cents: i64,
}

#[derive(Serialize, ToSchema)]
struct ExportedTenantMonthDto {
    receipts: Vec<ExportedTenantReceiptDto>,
    returned_cents: i64,
}

/// received_cents is without what was returned to the tenant.
#[derive(Serialize, ToSchema)]
struct ExportedLandlordMonthDto {
    received_cents: i64,
    late_charges_cents: i64,
    earned_fee_cents: i64,
    deducted_cents: i64,
}

/// tenant comes only for a tenant, and landlord only for a landlord: neither reads the part of the other.
#[derive(Serialize, ToSchema)]
struct ExportedRentalMonthDto {
    #[schema(example = "2027-02")]
    month: String,
    #[serde(with = "iso_date")]
    due_on: Date,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    is_dismissed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    tenant: Option<ExportedTenantMonthDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    landlord: Option<ExportedLandlordMonthDto>,
}

impl From<ExportedRentalMonth> for ExportedRentalMonthDto {
    fn from(month: ExportedRentalMonth) -> Self {
        let receipt = |one: ExportedTenantReceipt| ExportedTenantReceiptDto {
            received_on: one.received_on,
            amount_cents: one.amount_cents,
            late_charges_cents: one.late_charges_cents,
        };
        Self {
            month: month.month,
            due_on: month.due_on,
            rent_cents: month.rent_cents,
            condominium_fee_cents: month.condominium_fee_cents,
            property_tax_cents: month.property_tax_cents,
            is_dismissed: month.is_dismissed,
            tenant: month.tenant.map(|tenant| ExportedTenantMonthDto {
                receipts: tenant.receipts.into_iter().map(receipt).collect(),
                returned_cents: tenant.returned_cents,
            }),
            landlord: month.landlord.map(|landlord| ExportedLandlordMonthDto {
                received_cents: landlord.received_cents,
                late_charges_cents: landlord.late_charges_cents,
                earned_fee_cents: landlord.earned_fee_cents,
                deducted_cents: landlord.deducted_cents,
            }),
        }
    }
}

/// The file is read by the person, far from the screen that explains it.
fn months_note(rental: &ExportedRental) -> Option<&'static str> {
    if rental.months.is_empty() {
        return None;
    }
    Some(match rental.landlord {
        Some(_) => {
            "Recebido nesta locação. Estes valores são da locação inteira e podem não ser só a sua parte."
        }
        None => "Recebido nesta locação.",
    })
}

#[derive(Serialize, ToSchema)]
struct ExportedRentAdjustmentDto {
    #[serde(with = "iso_date")]
    starts_on: Date,
    old_rent_cents: i64,
    new_rent_cents: i64,
    /// Null when the rent was agreed.
    #[schema(example = "4.5")]
    percentage: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "rent_receiver is broker or landlord, and null when the broker does not manage the rental. fee_base is rent or rent_and_charges. transfer_percentage is the part of this landlord in the transfers, and never the one of another; left out without one"
)]
struct ExportedLandlordTermsDto {
    rent_receiver: Option<String>,
    fee_cents: Option<i64>,
    fee_percentage: Option<String>,
    fee_base: Option<String>,
    transfer_day: Option<i16>,
    brokerage_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "60")]
    transfer_percentage: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "kind is contract or inspection. The name of the file is left out because it may have the one of somebody else"
)]
struct ExportedRentalFileDto {
    kind: String,
    #[serde(with = "time::serde::rfc3339")]
    sent_at: OffsetDateTime,
}

impl From<ExportedRentalFile> for ExportedRentalFileDto {
    fn from(file: ExportedRentalFile) -> Self {
        Self {
            kind: file.kind,
            sent_at: file.sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A rental the person is or was in, without the other parties. roles are landlord, tenant and guarantor. kind is residential, commercial or vacation. rent_cents is the rent before the adjustments. has_ending_reason and has_adjustment_index: there is a written reason, or index, left out because it may speak of somebody else. landlord comes only for a landlord. files are all the ones of the rental, and are opened in the property"
)]
struct ExportedRentalDto {
    #[schema(example = "IM-0042")]
    property_code: String,
    roles: Vec<String>,
    kind: String,
    #[serde(with = "iso_date")]
    starts_on: Date,
    #[serde(with = "iso_date::option")]
    ends_on: Option<Date>,
    #[serde(with = "iso_date::option")]
    ended_on: Option<Date>,
    rent_cents: i64,
    adjustments: Vec<ExportedRentAdjustmentDto>,
    has_adjustment_index: bool,
    #[serde(with = "iso_date::option")]
    next_adjustment_on: Option<Date>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    due_day: i16,
    guarantee: Option<String>,
    #[serde(with = "iso_date::option")]
    guarantee_ends_on: Option<Date>,
    agreed_penalty_cents: Option<i64>,
    penalty_cents: Option<i64>,
    has_ending_reason: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    landlord: Option<ExportedLandlordTermsDto>,
    /// What the values of the months are, for who reads the file. Null without months.
    months_note: Option<&'static str>,
    /// Empty while the control of the months is off, and for who is only a guarantor.
    months: Vec<ExportedRentalMonthDto>,
    files: Vec<ExportedRentalFileDto>,
}

impl From<ExportedRental> for ExportedRentalDto {
    fn from(rental: ExportedRental) -> Self {
        let months_note = months_note(&rental);
        let adjustments = rental.adjustments.into_iter();
        let adjustments = adjustments.map(|one| ExportedRentAdjustmentDto {
            starts_on: one.starts_on,
            old_rent_cents: one.old_rent_cents,
            new_rent_cents: one.new_rent_cents,
            percentage: one.percentage,
        });
        Self {
            property_code: rental.property_code,
            roles: rental.roles,
            kind: rental.kind,
            starts_on: rental.starts_on,
            ends_on: rental.ends_on,
            ended_on: rental.ended_on,
            rent_cents: rental.rent_cents,
            adjustments: adjustments.collect(),
            has_adjustment_index: rental.has_adjustment_index,
            next_adjustment_on: rental.next_adjustment_on,
            condominium_fee_cents: rental.condominium_fee_cents,
            property_tax_cents: rental.property_tax_cents,
            due_day: rental.due_day,
            guarantee: rental.guarantee,
            guarantee_ends_on: rental.guarantee_ends_on,
            agreed_penalty_cents: rental.agreed_penalty_cents,
            penalty_cents: rental.penalty_cents,
            has_ending_reason: rental.has_ending_reason,
            landlord: rental.landlord.map(|terms| ExportedLandlordTermsDto {
                rent_receiver: terms.rent_receiver,
                fee_cents: terms.fee_cents,
                fee_percentage: terms.fee_percentage,
                fee_base: terms.fee_base,
                transfer_day: terms.transfer_day,
                brokerage_cents: terms.brokerage_cents,
                transfer_percentage: terms.transfer_percentage,
            }),
            months_note,
            months: rental.months.into_iter().map(Into::into).collect(),
            files: rental.files.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Given by the person, also for a property they do not own any more. file_sent_at is null without the signed file, whose name is left out because it may have the one of somebody else. It is opened with revealPropertyAuthorizationFile"
)]
struct ExportedAuthorizationDto {
    #[schema(example = "IM-0042")]
    property_code: String,
    purpose: String,
    given_to: String,
    is_exclusive: bool,
    #[serde(with = "iso_date::option")]
    exclusive_until: Option<Date>,
    #[serde(with = "iso_date")]
    starts_on: Date,
    #[serde(with = "iso_date::option")]
    ends_on: Option<Date>,
    #[serde(with = "iso_date::option")]
    ended_on: Option<Date>,
    fee_cents: Option<i64>,
    fee_percentage: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    file_sent_at: Option<OffsetDateTime>,
}

impl From<ExportedAuthorization> for ExportedAuthorizationDto {
    fn from(given: ExportedAuthorization) -> Self {
        Self {
            property_code: given.property_code,
            purpose: given.purpose,
            given_to: given.given_to,
            is_exclusive: given.is_exclusive,
            exclusive_until: given.exclusive_until,
            starts_on: given.starts_on,
            ends_on: given.ends_on,
            ended_on: given.ended_on,
            fee_cents: given.fee_cents,
            fee_percentage: given.fee_percentage,
            file_sent_at: given.file_sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "kind is registry_record, property_tax, floor_plan or other")]
struct ExportedPropertyDocumentDto {
    kind: String,
    #[serde(with = "time::serde::rfc3339")]
    sent_at: OffsetDateTime,
}

impl From<ExportedPropertyDocument> for ExportedPropertyDocumentDto {
    fn from(document: ExportedPropertyDocument) -> Self {
        Self {
            kind: document.kind,
            sent_at: document.sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedPropertyPhotoDto {
    caption: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    sent_at: OffsetDateTime,
}

impl From<ExportedPropertyPhoto> for ExportedPropertyPhotoDto {
    fn from(photo: ExportedPropertyPhoto) -> Self {
        Self {
            caption: photo.caption,
            sent_at: photo.sent_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExportedOwnerClosingDto {
    #[serde(with = "iso_date")]
    closed_on: Date,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the person owns. status, purpose, category and property_tax_period have the values of PropertyDto"
)]
struct ExportedPropertyDto {
    #[schema(example = "IM-0042")]
    code: String,
    #[serde(with = "time::serde::rfc3339")]
    linked_at: OffsetDateTime,
    title: String,
    status: String,
    purpose: String,
    category: String,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    condominium_name: Option<String>,
    reference_points: Vec<String>,
    registry_number: Option<String>,
    sale_price_cents: Option<i64>,
    rent_cents: Option<i64>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<String>,
    description: Option<String>,
    private_notes: Option<String>,
    /// Only what they are. The images are seen in the property.
    photos: Vec<ExportedPropertyPhotoDto>,
    /// Without the name of the file, which may have the one of another owner.
    documents: Vec<ExportedPropertyDocumentDto>,
}

impl From<ExportedProperty> for ExportedPropertyDto {
    fn from(property: ExportedProperty) -> Self {
        Self {
            code: property.code,
            linked_at: property.linked_at,
            title: property.title,
            status: property.status,
            purpose: property.purpose,
            category: property.category,
            state: property.state,
            city: property.city,
            district: property.district,
            zip_code: property.zip_code,
            street: property.street,
            number: property.number,
            complement: property.complement,
            block: property.block,
            unit: property.unit,
            condominium_name: property.condominium_name,
            reference_points: property.reference_points,
            registry_number: property.registry_number,
            sale_price_cents: property.sale_price_cents,
            rent_cents: property.rent_cents,
            condominium_fee_cents: property.condominium_fee_cents,
            property_tax_cents: property.property_tax_cents,
            property_tax_period: property.property_tax_period,
            description: property.description,
            private_notes: property.private_notes,
            photos: property.photos.into_iter().map(Into::into).collect(),
            documents: property.documents.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "A name, WhatsApp or e-mail that was replaced and is still stored")]
struct ExportedPreviousContactDto {
    name: Option<String>,
    whatsapp: Option<String>,
    email: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    replaced_at: OffsetDateTime,
}

impl From<ExportedPreviousContact> for ExportedPreviousContactDto {
    fn from(old: ExportedPreviousContact) -> Self {
        Self {
            name: old.previous.name,
            whatsapp: old.previous.whatsapp,
            email: old.previous.email,
            replaced_at: old.replaced_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "A request to change who brought the contact, without who asked")]
struct ExportedOwnershipRequestDto {
    to: OwnershipDto,
    status: RequestStatusDto,
    reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<ExportedOwnershipRequest> for ExportedOwnershipRequestDto {
    fn from(request: ExportedOwnershipRequest) -> Self {
        Self {
            to: request.to.into(),
            status: request.status.into(),
            reason: request.reason,
            created_at: request.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "A request to erase data of this person")]
struct ExportedErasureRequestDto {
    target: &'static str,
    block: Option<DataBlockDto>,
    status: ErasureStatusDto,
    reason: Option<String>,
    contest_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<ExportedErasureRequest> for ExportedErasureRequestDto {
    fn from(request: ExportedErasureRequest) -> Self {
        Self {
            target: request.target.as_str(),
            block: match request.target {
                ErasureTarget::Block(block) => Some(block.into()),
                _ => None,
            },
            status: request.status.into(),
            reason: request.reason,
            contest_reason: request.contest_reason,
            created_at: request.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "A value that another person of the agency changed and is still kept")]
struct KeptValueDto {
    block: DataBlockDto,
    value: Value,
    #[serde(with = "time::serde::rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
}

impl From<KeptValue> for KeptValueDto {
    fn from(kept: KeptValue) -> Self {
        Self {
            block: kept.block.into(),
            value: kept.value,
            changed_at: kept.replaced_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ContactExportResponse {
    data: ContactExportDto,
}

impl From<ContactExport> for ContactExportResponse {
    fn from(export: ContactExport) -> Self {
        let id = export.contact.id();
        Self {
            data: ContactExportDto {
                contact: export.contact.into(),
                merged_contacts: export.merged_contacts.into_iter().map(Into::into).collect(),
                labels: exported(export.labels, Into::into),
                leads: exported(export.leads, Into::into),
                consents: export.consents.into_iter().map(Into::into).collect(),
                deals: exported(export.deals, |deal| ExportedDealDto::new(id, deal)),
                activities: exported(export.activities, Into::into),
                follow_ups: exported(export.follow_ups, Into::into),
                kept_values: export.kept_values.into_iter().map(Into::into).collect(),
                files_of_removed_deals: export.files_of_removed_deals,
                properties: exported(export.properties, Into::into),
                closings_as_owner: export
                    .closings_as_owner
                    .into_iter()
                    .map(|closed_on| ExportedOwnerClosingDto { closed_on })
                    .collect(),
                property_authorizations: exported(export.property_authorizations, Into::into),
                rentals: exported(export.rentals, Into::into),
                rental_transfers: exported(export.rental_transfers, Into::into),
                previous_contacts: export
                    .previous_contacts
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                erasure_requests: export
                    .erasure_requests
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                ownership_requests: export
                    .ownership_requests
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                referral: export.referral.map(|referral| ExportedReferralDto {
                    recorded_at: referral.recorded_at,
                    note: referral.note,
                    invalid_reason: referral.invalid_reason,
                }),
                referrals_made: export.referrals_made.into_iter().map(Into::into).collect(),
                property_referrals: export
                    .property_referrals
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                property_referrals_made: export
                    .property_referrals_made
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                property_search: export.property_search.map(Into::into),
                files: exported(export.documents, |document| (&document).into()),
            },
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListRemovedContactsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    /// Name or WhatsApp, whole or in part.
    #[param(max_length = 200)]
    pub text: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct RemovedContactDto {
    id: Uuid,
    name: String,
    /// The last 4 digits, to tell two people with the same name apart.
    whatsapp_last_digits: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    removed_at: OffsetDateTime,
    /// True when another broker brought the customer: erasing takes `POST /contacts/{id}/erasure-requests`.
    takes_a_request: bool,
    /// There already is an open request to erase the whole customer: another one is refused.
    has_open_request: bool,
}

#[derive(Serialize, ToSchema)]
pub struct RemovedContactListResponse {
    data: Vec<RemovedContactDto>,
    meta: PageMeta,
}

impl From<ListRemovedContactsResponse> for RemovedContactListResponse {
    fn from(listed: ListRemovedContactsResponse) -> Self {
        let data = listed
            .data
            .into_iter()
            .map(|contact| RemovedContactDto {
                id: contact.id,
                name: contact.name,
                whatsapp_last_digits: contact.whatsapp_last_digits,
                removed_at: contact.removed_at,
                takes_a_request: contact.takes_a_request,
                has_open_request: contact.has_open_request,
            })
            .collect();
        Self {
            data,
            meta: listed.meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SameWhatsAppDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct RestorationPreviewDto {
    /// Open follow-ups that go back to the agenda with the customer.
    follow_ups: u64,
    /// Among them, the ones of the days before.
    late_follow_ups: u64,
    /// Customers in the lists with the same WhatsApp, at most 20. They do not stop it.
    same_whatsapp: Vec<SameWhatsAppDto>,
}

#[derive(Serialize, ToSchema)]
pub struct RestorationPreviewResponse {
    data: RestorationPreviewDto,
}

impl From<PreviewRestorationResponse> for RestorationPreviewResponse {
    fn from(preview: PreviewRestorationResponse) -> Self {
        let preview = preview.data;
        let same_whatsapp = preview
            .same_whatsapp
            .into_iter()
            .map(|other| SameWhatsAppDto {
                id: other.id,
                name: other.name,
            })
            .collect();
        Self {
            data: RestorationPreviewDto {
                follow_ups: preview.follow_ups,
                late_follow_ups: preview.late_follow_ups,
                same_whatsapp,
            },
        }
    }
}
