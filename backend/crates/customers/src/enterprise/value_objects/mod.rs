pub mod birthday;
mod email;
mod fee;
mod missing;
mod options;
pub mod original_term;
mod ownership;
mod placement;
pub mod retention;
mod rg;
mod site_address;
pub mod text;
mod uploaded_file;
mod whatsapp;

pub use email::Email;
pub use fee::{Fee, FeePercentage};
pub use missing::{MissingDealField, MissingPartyField};
pub use options::{
    ContactProfile, ContactType, DocumentKind, FileType, LabelColor, LeadIntent, LeadSource,
    LegalBasis, LossReason, MaritalStatus, PartyRole, PropertyUse, RecordKind, StageKind,
};
pub use ownership::{Origin, Ownership};
pub use placement::Placement;
pub use rg::Rg;
pub use site_address::SiteAddress;
pub use uploaded_file::{MAX_FILE_BYTES, UploadedFile};
pub use whatsapp::WhatsApp;
