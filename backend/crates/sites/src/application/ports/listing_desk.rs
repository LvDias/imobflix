use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{PropertyHold, Purpose, PurposeHold, TemporaryImage};

/// One purpose that the property has, open or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposeState {
    pub purpose: Purpose,
    pub price_cents: Option<i64>,
    /// The first one is the one to show.
    pub holds: Vec<PurposeHold>,
    /// The last day of the authorization that counts for it. With `AuthorizationOver`, the day it was over.
    pub authorization_ends_on: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingRow {
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
    pub cover: Vec<TemporaryImage>,
    pub is_chosen: bool,
    pub is_reserved: bool,
    pub holds: Vec<PropertyHold>,
    pub purposes: Vec<PurposeState>,
    /// From 1 to 6.
    pub highlight_position: Option<i16>,
    /// The internal text changed after the one of the site was checked.
    pub has_changed_text: bool,
    pub new_photos: u32,
    /// Zero for a property that was never chosen.
    pub version: i64,
}

impl ListingRow {
    /// Whether the public sees it when the site is on.
    pub fn is_shown(&self) -> bool {
        self.is_chosen
            && self.holds.is_empty()
            && self.purposes.iter().any(|state| state.holds.is_empty())
    }

    /// Whether something that was chosen is out, in one purpose or in all of them.
    pub fn has_hold(&self) -> bool {
        self.is_chosen
            && (!self.holds.is_empty() || self.purposes.iter().any(|state| !state.holds.is_empty()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListingCounts {
    pub chosen: u32,
    pub shown: u32,
    pub shown_for_sale: u32,
    pub shown_for_rent: u32,
    /// The rows with `ListingRow::has_hold`.
    pub with_hold: u32,
    /// Among `with_hold`, the chosen ones with `PropertyHold::NotChecked`: a text changed after the check.
    pub waiting_check: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListingRowFilter {
    /// `false`: the ones that may still be chosen.
    pub is_chosen: bool,
    /// Only the ones that nothing but the check of the texts holds.
    pub only_ready: bool,
    /// Only the ones with `ListingRow::has_hold`.
    pub has_hold: bool,
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPhoto {
    pub photo_id: Uuid,
    pub images: Vec<TemporaryImage>,
    pub is_chosen: bool,
    /// The one of the site, or of the property while it was never chosen.
    pub caption: Option<String>,
}

/// What the broker reads and checks before a property goes to the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingDraft {
    pub row: ListingRow,
    /// `None`: the automatic one is shown.
    pub title: Option<String>,
    pub automatic_title: String,
    /// The one of the site, or of the property while it was never chosen.
    pub description: Option<String>,
    pub property_description: Option<String>,
    /// In the order of the property.
    pub photos: Vec<DraftPhoto>,
    /// Of what was read of the property. The change sends it back, and with another one now it is a conflict.
    pub source_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPhoto {
    pub photo_id: Uuid,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveListing {
    pub property_id: Uuid,
    pub version: i64,
    pub source_hash: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub photos: Vec<ChosenPhoto>,
    /// The person said that there is no name, phone or address of the owner. Without it nothing is saved.
    pub is_checked: bool,
    /// Without it, a text that looks like it has one of these is a validation error on `accepts_findings`.
    pub accepts_findings: bool,
    /// The photos that the person could see, chosen or not. Any other one is told as new.
    pub seen_photo_ids: Vec<Uuid>,
    /// The photos that came after the last check are still to be looked at: it only comes back as it was.
    pub keeps_new_photos: bool,
}

/// The properties of the site in the panel. Each one checks what the person may do, and writes the audit.
#[async_trait]
pub trait ListingDesk: Send + Sync {
    async fn counts(&self, actor: &Actor) -> Result<ListingCounts, UseCaseError>;

    async fn list(
        &self,
        actor: &Actor,
        filter: &ListingRowFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError>;

    async fn draft(&self, actor: &Actor, property_id: Uuid) -> Result<ListingDraft, UseCaseError>;

    /// Puts it on the site, or changes what is there.
    async fn save(&self, actor: &Actor, listing: SaveListing) -> Result<ListingRow, UseCaseError>;

    /// The texts stay.
    async fn take_off(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<ListingRow, UseCaseError>;

    /// All of them, in order. One that is not here stops being highlighted.
    async fn highlight(&self, actor: &Actor, property_ids: &[Uuid]) -> Result<(), UseCaseError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(purpose: Purpose, holds: Vec<PurposeHold>) -> PurposeState {
        PurposeState {
            purpose,
            price_cents: Some(250_000),
            holds,
            authorization_ends_on: None,
        }
    }

    fn row(purposes: Vec<PurposeState>) -> ListingRow {
        ListingRow {
            property_id: Uuid::now_v7(),
            code_number: 42,
            title: "Apartamento, Setor Exemplo".into(),
            cover: Vec::new(),
            is_chosen: true,
            is_reserved: false,
            holds: Vec::new(),
            purposes,
            highlight_position: None,
            has_changed_text: false,
            new_photos: 0,
            version: 1,
        }
    }

    #[test]
    fn one_open_purpose_is_enough() {
        let over = || vec![PurposeHold::AuthorizationOver];
        let both = |sale, rent| row(vec![state(Purpose::Sale, sale), state(Purpose::Rent, rent)]);

        assert!(both(vec![], vec![]).is_shown());
        assert!(both(vec![], over()).is_shown());
        assert!(both(over(), vec![]).is_shown());
        assert!(!both(over(), over()).is_shown());
        assert!(!row(Vec::new()).is_shown());

        assert!(!both(vec![], vec![]).has_hold());
        assert!(both(vec![], over()).has_hold());
        assert!(both(over(), vec![]).has_hold());
        assert!(both(over(), over()).has_hold());
    }

    #[test]
    fn what_holds_the_property_holds_every_purpose() {
        let open = row(vec![state(Purpose::Sale, vec![])]);
        let sold = ListingRow {
            holds: vec![PropertyHold::Sold],
            ..open.clone()
        };
        let taken_off = ListingRow {
            is_chosen: false,
            ..open
        };
        assert!(!sold.is_shown() && sold.has_hold());
        assert!(!taken_off.is_shown() && !taken_off.has_hold());
    }
}
