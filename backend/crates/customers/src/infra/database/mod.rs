pub mod activities;
mod closing_owners;
mod confirmed_erasures;
mod contact_names;
pub mod contacts;
mod data_facts;
mod deal_names;
pub mod deals;
pub mod departure;
mod departure_hold;
mod departure_package;
mod departure_requests;
mod erasure;
mod erasure_closings;
mod followed_deals;
mod hold_facts;
pub mod leads;
mod membership;
mod owned_properties;
pub mod owner_notices;
mod ownership_requests;
pub mod places;
mod postgres_activity_repository;
mod postgres_arrival_card_repository;
mod postgres_arrival_repository;
mod postgres_broker_request_repository;
mod postgres_checklist_repository;
mod postgres_closing_answer_repository;
mod postgres_contact_document_repository;
mod postgres_contact_repository;
mod postgres_contract_template_repository;
mod postgres_deal_query;
mod postgres_deal_repository;
mod postgres_departure_notice_repository;
mod postgres_departure_package_repository;
mod postgres_departure_record_repository;
mod postgres_departure_repository;
mod postgres_departure_request_repository;
mod postgres_erasure_request_repository;
mod postgres_follow_up_repository;
mod postgres_hold_repository;
mod postgres_label_repository;
mod postgres_lead_form_repository;
mod postgres_lead_repository;
mod postgres_lost_file_repository;
mod postgres_number_query;
mod postgres_original_term_repository;
mod postgres_owner_notice_repository;
mod postgres_ownership_repository;
mod postgres_ownership_request_repository;
mod postgres_privacy_repository;
mod postgres_property_arrival_repository;
mod postgres_property_copy_repository;
mod postgres_property_search_repository;
mod postgres_referral_repository;
mod postgres_request_to_answer_repository;
mod postgres_site_lead_repository;
mod postgres_stage_repository;
mod postgres_waiting_term_repository;
mod property_searches;
mod record_access;
mod referrals;
mod reserved_deals;
mod scope;
mod site_lead_notices;
pub mod stages;
mod targets;

pub use contact_names::{
    HeldContact, NamedContact, NamedInRecord, contact_names, contact_names_in_record,
    contacts_named, hold_contacts, hold_for_rental, read_named_in_record,
};
pub use deal_names::{NamedDeal, deal_names};
pub use erasure_closings::needs_answer_of;
pub use followed_deals::{FollowedDeal, followed_deals};
pub use membership::{hold_for_departure as hold_member_alone, hold_for_write};
pub use owned_properties::{
    OwnedProperties, PropertiesLeaving, PropertyArrival, PropertyPackage, RentalsOnTheWay,
};
pub use postgres_activity_repository::PostgresActivityRepository;
pub use postgres_arrival_card_repository::PostgresArrivalCardRepository;
pub use postgres_arrival_repository::PostgresArrivalRepository;
pub use postgres_broker_request_repository::PostgresBrokerRequestRepository;
pub use postgres_checklist_repository::PostgresChecklistRepository;
#[cfg(test)]
pub use postgres_closing_answer_repository::TheseManagers;
pub use postgres_closing_answer_repository::{AccountManagers, PostgresClosingAnswerRepository};
pub use postgres_contact_document_repository::PostgresContactDocumentRepository;
pub use postgres_contact_repository::PostgresContactRepository;
pub use postgres_contract_template_repository::PostgresContractTemplateRepository;
pub use postgres_deal_query::PostgresDealQuery;
pub use postgres_deal_repository::{PostgresDealRepository, PropertyLock};
pub use postgres_departure_notice_repository::PostgresDepartureNoticeRepository;
pub use postgres_departure_package_repository::PostgresDeparturePackageRepository;
pub use postgres_departure_record_repository::PostgresDepartureRecordRepository;
pub use postgres_departure_repository::PostgresDepartureRepository;
pub use postgres_departure_request_repository::PostgresDepartureRequestRepository;
pub use postgres_erasure_request_repository::PostgresErasureRequestRepository;
pub use postgres_follow_up_repository::{
    DueToday, PostgresFollowUpRepository, appointment_hours, due_today,
};
pub use postgres_hold_repository::PostgresHoldRepository;
pub use postgres_label_repository::PostgresLabelRepository;
pub use postgres_lead_form_repository::PostgresLeadFormRepository;
pub use postgres_lead_repository::PostgresLeadRepository;
pub use postgres_lost_file_repository::PostgresLostFileRepository;
pub use postgres_number_query::PostgresNumberQuery;
pub use postgres_original_term_repository::PostgresOriginalTermRepository;
pub use postgres_owner_notice_repository::PostgresOwnerNoticeRepository;
pub use postgres_ownership_repository::PostgresOwnershipRepository;
pub use postgres_ownership_request_repository::PostgresOwnershipRequestRepository;
pub use postgres_privacy_repository::PostgresPrivacyRepository;
pub use postgres_property_arrival_repository::PostgresPropertyArrivalRepository;
pub use postgres_property_copy_repository::PostgresPropertyCopyRepository;
pub use postgres_property_search_repository::PostgresPropertySearchRepository;
pub use postgres_referral_repository::PostgresReferralRepository;
pub use postgres_request_to_answer_repository::PostgresRequestToAnswerRepository;
pub use postgres_site_lead_repository::PostgresSiteLeadRepository;
pub use postgres_stage_repository::PostgresStageRepository;
pub use postgres_waiting_term_repository::PostgresWaitingTermRepository;
pub use record_access::{LastAnonymized, RecordIds, RecordLock, lock_records, records_seen};
pub use reserved_deals::{
    has_open_deal, hold_reserved_deal, seen_deals, standing_of_reserved_deals,
};
pub use site_lead_notices::PostgresSiteLeadNoticeRepository;
#[cfg(test)]
pub use site_lead_notices::mark as mark_site_lead;

use shared_kernel::UseCaseError;

fn stored<T>(column: &str, value: Option<T>) -> Result<T, UseCaseError> {
    value.ok_or_else(|| UseCaseError::Internal(format!("invalid {column} in the database")))
}

#[cfg(test)]
mod departure_columns;
#[cfg(test)]
mod ownership_tests;
