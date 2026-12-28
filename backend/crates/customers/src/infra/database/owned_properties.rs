use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::Member;
use crate::application::repositories::traits::{
    ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, CopyOutside, DealUnit, Departed,
    DepartedProperty, DepartureProperty, ErasedProperties, Exported, ExportedAuthorization,
    ExportedProperty, ExportedRental, ExportedRentalTransfer, KeptOriginals, LeftUnits,
    OwnedProperty, PersonRental, PropertiesOnTheWay, PropertiesPreview, PropertyFile,
    PropertyFileArriving, PropertyFileCopy, PropertyReferrals, PropertyToCopy,
};
use crate::enterprise::entities::AgencyMember;

/// What a copy decided of a property, once its people are held.
pub struct PropertyPackage<'a> {
    pub property: &'a PropertyToCopy,
    /// Everyone in the property.
    pub held: &'a [Uuid],
    /// Of them, who goes with the broker.
    pub going: &'a [Uuid],
    pub files: &'a [PropertyFileCopy],
    /// The losses decided until then already hold.
    pub decided_until: OffsetDateTime,
    pub now: OffsetDateTime,
}

/// Into the individual account, once its people are there.
pub struct PropertyArrival<'a> {
    pub property: &'a ArrivingProperty,
    pub workspace_id: Uuid,
    /// Who left, in that account.
    pub broker: &'a Member,
    /// Of each one in the account it left, the record there. Who has none did not arrive or was erased.
    pub linked: &'a [(Uuid, Uuid)],
    pub papers: &'a [PropertyFileArriving],
    pub now: OffsetDateTime,
}

/// What a departure decided of the properties of the broker, once their people are held or go.
pub struct PropertiesLeaving<'a> {
    pub departure_id: Uuid,
    pub leaver: Uuid,
    pub going: &'a [Uuid],
    /// Until the last hold of someone in them ends.
    pub waiting: &'a [Uuid],
    pub now: OffsetDateTime,
}

/// The rentals of a customer in the properties that wait for the broker who left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RentalsOnTheWay {
    pub has_one_in_force: bool,
    pub ended_on: Option<Date>,
}

/// The properties of who the transaction already holds. The implementation locks them by id,
/// after the contacts and the deals (ADR 0004).
#[async_trait]
pub trait OwnedProperties: Send + Sync {
    /// Every one that the person owns, authorized or rents. Before reading what keeps their data, and
    /// before `move_owner` and `erase_owner`, which only wait for the same ones.
    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<(), UseCaseError>;

    /// In a departure, all of the customers it holds and all that `leaver` captures, at once.
    async fn lock_for_departure(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaver: Uuid,
        contact_ids: &[Uuid],
    ) -> Result<(), UseCaseError>;

    /// All that `leaver` captures, by code. In a departure, after the lock.
    async fn list_captured(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaver: Uuid,
    ) -> Result<Vec<DepartureProperty>, UseCaseError>;

    /// What is of the broker leaves or waits, and what is of the agency stays without a captor.
    async fn leave(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        leaving: PropertiesLeaving<'_>,
    ) -> Result<(), UseCaseError>;

    /// At the end of a hold, once: the property the deal sells and all that wait in these departures.
    async fn lock_waiting(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_ids: &[Uuid],
        sold: Option<Uuid>,
    ) -> Result<(), UseCaseError>;

    /// Whether one that waits in this departure would leave, once only `held` are held.
    async fn would_waiting_leave(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_id: Uuid,
        held: &[Uuid],
    ) -> Result<bool, UseCaseError>;

    /// They leave, after `lock_waiting`. Answers whether any did.
    async fn waiting_leave(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        departure_id: Uuid,
        held: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    /// The ones of the broker in a departure, by code.
    async fn list_departed(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_id: Uuid,
    ) -> Result<Vec<DepartedProperty>, UseCaseError>;

    /// Of each departure that has some. One with somebody of `kept` in it is not late.
    async fn on_the_way(
        &self,
        conn: &mut PgConnection,
        departure_ids: &[Uuid],
        kept: &[Uuid],
    ) -> Result<Vec<(Uuid, PropertiesOnTheWay)>, UseCaseError>;

    /// Whether any that left in one of these departures did not arrive yet.
    async fn wait_for_who_left(
        &self,
        conn: &mut PgConnection,
        departure_ids: &[Uuid],
    ) -> Result<bool, UseCaseError>;

    /// The properties of a broker who left that name the person and have no copy outside yet.
    async fn list_only_copies(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError>;

    /// What left with a broker, was not emptied and has no copy outside yet, by when it left.
    async fn list_to_copy(
        &self,
        conn: &mut PgConnection,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError>;

    /// Everyone in the property, and whether they own it.
    async fn people_to_copy(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError>;

    async fn files_to_copy(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        going: &[Uuid],
        decided_until: OffsetDateTime,
    ) -> Result<Vec<PropertyFile>, UseCaseError>;

    /// The database is on the same disk.
    fn has_room_for(&self, bytes: i64) -> Result<bool, UseCaseError>;

    /// False when the property no longer waits, or a person or a file of it changed since they were read.
    async fn store_package(
        &self,
        conn: &mut PgConnection,
        package: PropertyPackage<'_>,
    ) -> Result<bool, UseCaseError>;

    async fn package_keys_in_use(
        &self,
        conn: &mut PgConnection,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError>;

    /// The ones that left before this day and whose package was checked until then, by when they left.
    async fn originals_due(
        &self,
        conn: &mut PgConnection,
        left_before: Date,
        checked_until: OffsetDateTime,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError>;

    /// With its package, once its people are held. False when it is not due any more.
    async fn hold_original(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        left_before: Date,
        checked_until: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn property_outside(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        decided_until: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError>;

    /// After `hold_original`. The package stays as it is. Answers the files to delete.
    async fn erase_original(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    async fn count_kept_originals(
        &self,
        conn: &mut PgConnection,
        left_before: Date,
    ) -> Result<KeptOriginals, UseCaseError>;

    /// With content, or with photos left. `user_id` is left empty.
    async fn list_arriving(
        &self,
        conn: &mut PgConnection,
    ) -> Result<Vec<ArrivingProperty>, UseCaseError>;

    /// Everyone who goes with it, by id, and whether they own it.
    async fn package_people(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError>;

    /// Until the end of the transaction. False when it was delivered or erased.
    async fn hold_package(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// Before any file is copied to it, so that the cleanup looks there.
    async fn open_account(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
    ) -> Result<(), UseCaseError>;

    async fn papers_to_arrive(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError>;

    /// The caller holds the package and every record in `linked`.
    async fn arrive(
        &self,
        conn: &mut PgConnection,
        arrival: PropertyArrival<'_>,
    ) -> Result<ArrivedPropertyFiles, UseCaseError>;

    /// The caller holds the package. Answers the files of it, to erase.
    async fn erase_package(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    /// Theirs, in the properties of this departure that did not arrive.
    async fn rentals_on_the_way(
        &self,
        conn: &mut PgConnection,
        departed: Departed,
    ) -> Result<RentalsOnTheWay, UseCaseError>;

    /// Out of every copy of a property that did not arrive. The one they owned alone goes whole, unless
    /// `keeps_theirs`. The caller holds the person. Answers the files, to erase in the folder of the departure.
    async fn erase_from_packages(
        &self,
        conn: &mut PgConnection,
        departed: Departed,
        keeps_theirs: bool,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    async fn photos_to_arrive(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn photo_to_arrive(
        &self,
        conn: &mut PgConnection,
        photo: ArrivingPropertyPhoto,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError>;

    async fn arrive_photo(
        &self,
        conn: &mut PgConnection,
        photo: ArrivingPropertyPhoto,
        copied: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError>;

    /// True when a loss decided until then covers this file of a package, which is not there: only its line stays.
    async fn give_up_file(
        &self,
        conn: &mut PgConnection,
        file_id: Uuid,
        decided_until: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    /// Each person in a property that left or waits to leave, and when the last copy of theirs was checked.
    /// None: one of them has no copy yet. Of every account without `workspace_id`.
    async fn last_copies(
        &self,
        conn: &mut PgConnection,
        workspace_id: Option<Uuid>,
    ) -> Result<Vec<(Uuid, Option<OffsetDateTime>)>, UseCaseError>;

    /// Also of removed properties, and of the ones the person does not own.
    async fn list_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError>;

    async fn export_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRental>>, UseCaseError>;

    /// Of each development, also of a removed one: a deal of the person names the development.
    async fn developer_names(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        development_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, UseCaseError>;

    /// The units that these deals are linked to (`unit_ids`) or reserved, also in a closed reservation.
    async fn units_of(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        deal_ids: &[Uuid],
        unit_ids: &[Uuid],
    ) -> Result<Vec<DealUnit>, UseCaseError>;

    /// The deals, which the caller holds, leave every reservation. Asked after `erase_owner`: a unit is locked after
    /// the properties.
    async fn leave_units(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        deal_ids: &[Uuid],
        unit_ids: &[Uuid],
    ) -> Result<LeftUnits, UseCaseError>;

    /// The ones made to the person, also in a rental that they left.
    async fn export_rental_transfers(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRentalTransfer>>, UseCaseError>;

    /// Only of the properties that `only_captor` captures, when there is one, and none of what left.
    async fn export_referrals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        only_captor: Option<Uuid>,
    ) -> Result<PropertyReferrals, UseCaseError>;

    /// Takes the person out of the referrals they made, with what was typed. `erase_owner` already does it.
    async fn erase_referrer(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<(), UseCaseError>;

    /// Without the removed ones.
    async fn owns_any(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// An owner, who gave an authorization or who is in a rental, also of a removed property.
    async fn is_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// The captors of the brokers' own properties, also of removed ones, that name any of these people.
    async fn captors(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn list(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError>;

    /// `left_as`: who they were in the accounts that a broker left with them.
    async fn preview(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        left_as: &[Uuid],
    ) -> Result<PropertiesPreview, UseCaseError>;

    async fn export_authorizations(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedAuthorization>>, UseCaseError>;

    async fn export(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedProperty>>, UseCaseError>;

    async fn move_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        kept_and_removed: [Uuid; 2],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The ones that were emptied, because nobody else owns them. The caller already saw, with
    /// the properties held, that no rental keeps the data.
    async fn erase_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError>;
}

/// For who may not see the property.
const NAMED_THERE: &str =
    "Esta mudança não pode ser feita agora. Fale com o titular ou um administrador.";
const NAMED_IN_ONE_OF_A_BROKER: &str = "Este cliente está em um imóvel de corretor, que pode estar em Removidos. Um imóvel de corretor só aceita clientes que ele trouxe. Mude antes o lado do imóvel ou tire o cliente dele.";
const NAMED_IN_YOURS: &str = "Este cliente está em um imóvel seu, que pode estar em Removidos. Um imóvel seu só aceita clientes que você trouxe. Mude antes o lado do imóvel ou tire o cliente dele.";

/// For the e-mails to who left. One that only waits to leave does not count.
pub async fn has_properties_that_wait(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    user_id: Uuid,
) -> Result<bool, UseCaseError> {
    let departures: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM customers.departures WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?;
    properties.wait_for_who_left(conn, &departures).await
}

/// A broker's own property only names customers that the broker brought. The caller holds these people,
/// and `brought_by` is who will have brought them. `who` is told of the property when they see it.
pub async fn refuse_named_by_another_captor(
    properties: &dyn OwnedProperties,
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
    brought_by: Option<Uuid>,
    who: Option<AgencyMember>,
) -> Result<(), UseCaseError> {
    let mut captors = properties.captors(conn, workspace_id, contact_ids).await?;
    captors.retain(|captor| Some(*captor) != brought_by);
    if captors.is_empty() {
        return Ok(());
    }
    let message = match who {
        Some(who) if who.is_manager => NAMED_IN_ONE_OF_A_BROKER,
        Some(who) if captors.iter().all(|captor| *captor == who.id) => NAMED_IN_YOURS,
        _ => NAMED_THERE,
    };
    Err(UseCaseError::Refused(message.into()))
}
