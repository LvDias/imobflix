pub mod birthday;
mod email;
mod options;
mod placement;
mod rg;
pub mod text;
mod uploaded_file;
mod whatsapp;

pub use email::Email;
pub use options::{
    ContactProfile, ContactType, DocumentKind, FileType, LeadIntent, LeadSource, LegalBasis,
    LossReason, MaritalStatus, PartyRole, PropertyUse, RecordKind, StageKind,
};
pub use placement::Placement;
pub use rg::Rg;
pub use uploaded_file::{MAX_FILE_BYTES, UploadedFile};
pub use whatsapp::WhatsApp;
