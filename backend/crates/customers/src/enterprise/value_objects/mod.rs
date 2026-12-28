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
mod whatsapp;

pub use email::Email;
pub use fee::{Fee, FeePercentage};
pub use missing::{MissingDealField, MissingPartyField};
pub use options::{
    ContactProfile, ContactType, DocumentKind, FunnelKind, LabelColor, LeadIntent, LeadSource,
    LegalBasis, LossReason, MaritalStatus, PartyRole, PropertyUse, ProposalSide, ProposalStatus,
    RecordKind, SearchPurpose, SearchedCategory, SimpleStage, StageKind, TemplateKind,
};
pub use ownership::{Origin, Ownership};
pub use placement::Placement;
pub use rg::Rg;
pub use shared_kernel::{FileType, MAX_FILE_BYTES, UploadedFile};
pub use site_address::SiteAddress;
pub use whatsapp::WhatsApp;
