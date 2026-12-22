mod activity;
mod contact;
mod deal;
mod follow_up;
mod lead;
mod stage;

pub use activity::{Activity, ActivityContent, ActivityData, ActivityTarget, HistoryChange};
pub use contact::{Address, Contact, ContactData};
pub use deal::{Deal, DealData, DealParty, Property};
pub use follow_up::{FollowUp, FollowUpData, business_minute};
pub use lead::{Lead, LeadData, Utm};
pub use stage::{Funnel, Stage};
