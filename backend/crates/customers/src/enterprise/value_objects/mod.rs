pub mod birthday;
mod email;
mod options;
mod placement;
mod rg;
pub mod text;
mod whatsapp;

pub use email::Email;
pub use options::{
    ContactProfile, ContactType, LeadIntent, LeadSource, LegalBasis, LossReason, MaritalStatus,
    PartyRole, PropertyUse, RecordKind, StageKind,
};
pub use placement::Placement;
pub use rg::Rg;
pub use whatsapp::WhatsApp;
