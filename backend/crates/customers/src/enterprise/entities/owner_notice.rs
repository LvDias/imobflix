use std::fmt;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

macro_rules! notice_kinds {
    ($($kind:ident = $name:literal),+ $(,)?) => {
        /// What another person did to a customer that a broker brought.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum OwnerNoticeKind { $($kind),+ }

        impl OwnerNoticeKind {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$kind => $name),+ }
            }

            pub fn parse(value: &str) -> Option<Self> {
                match value { $($name => Some(Self::$kind),)+ _ => None }
            }
        }
    };
}

notice_kinds! {
    ContactEdited = "contact_edited",
    ContactMerged = "contact_merged",
    ContactAssigned = "contact_assigned",
    ContactExported = "contact_exported",
    DealEdited = "deal_edited",
    DealMoved = "deal_moved",
    DealClosed = "deal_closed",
    DealLost = "deal_lost",
    DealReopened = "deal_reopened",
    RequestOpened = "request_opened",
    RequestAccepted = "request_accepted",
    RequestRefused = "request_refused",
    RequestCancelled = "request_cancelled",
    ErasureRequested = "erasure_requested",
    ErasureContested = "erasure_contested",
    ErasureAttached = "erasure_attached",
    ErasureCancelled = "erasure_cancelled",
    ErasureApplied = "erasure_applied",
    ErasureFallen = "erasure_fallen",
    ErasureTermEnding = "erasure_term_ending",
    ErasureQuestion = "erasure_question",
    ErasureRetained = "erasure_retained",
    ErasureItems = "erasure_items",
    CustomerRequest = "customer_request",
    PropertyEdited = "property_edited",
    PropertyStatusChanged = "property_status_changed",
}

/// What the customer was called and where they answered before the change. Without it the broker
/// would lose the way to talk to their own customer.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviousContact {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whatsapp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

impl fmt::Debug for PreviousContact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PreviousContact(..)")
    }
}

/// About a contact the reader sees now. Of any other, only that something happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeAbout {
    pub contact_id: Uuid,
    pub contact_name: String,
    pub is_contact_removed: bool,
    pub deal: Option<(Uuid, Option<String>)>,
    pub fields: Vec<String>,
    pub previous: Option<PreviousContact>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerNotice {
    pub id: Uuid,
    pub kind: OwnerNoticeKind,
    /// None: the request lost its sense, and nobody cancelled it by hand.
    pub actor_member_id: Option<Uuid>,
    pub left_deal: bool,
    pub occurred_at: OffsetDateTime,
    pub is_seen: bool,
    /// What it asks to confirm is of who left, and not in the list of the requests to erase.
    pub waits_in_departures: bool,
    pub about: Option<NoticeAbout>,
    /// Its id and the sections that changed, whether or not the reader still sees it.
    pub property: Option<(Uuid, Vec<String>)>,
}
