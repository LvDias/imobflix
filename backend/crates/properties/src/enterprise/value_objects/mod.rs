mod field;
mod options;
mod photo;
mod registry_number;
// shortcut: what only the adjustment and the ending use waits for them
#[allow(dead_code)]
pub mod rental_math;
pub mod text;

pub use field::Field;
pub use options::{
    AreaUnit, AuthorizationEventKind, AuthorizationField, BuildingUse, Category, DocumentKind,
    Guarantee, HistoryKind, PhotoStatus, PriceKind, Purpose, RentReceiver, RentalEventKind,
    RentalFeeBase, RentalGuarantee, RentalKind, RentalRole, Section, Status, TaxPeriod,
};
pub use photo::{CAPTION, MAX_PHOTO_BYTES, MAX_PHOTOS, PhotoFile, PhotoType, PhotoVersion};
pub use registry_number::RegistryNumber;
