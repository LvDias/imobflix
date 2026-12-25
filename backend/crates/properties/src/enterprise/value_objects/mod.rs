mod field;
mod options;
mod photo;
mod registry_number;
// shortcut: only its tests use it, until the rules of the rental come
#[allow(dead_code)]
mod rental_math;
pub mod text;

pub use field::Field;
pub use options::{
    AreaUnit, AuthorizationEventKind, AuthorizationField, BuildingUse, Category, DocumentKind,
    Guarantee, HistoryKind, PhotoStatus, PriceKind, Purpose, Section, Status, TaxPeriod,
};
pub use photo::{CAPTION, MAX_PHOTO_BYTES, MAX_PHOTOS, PhotoFile, PhotoType, PhotoVersion};
pub use registry_number::RegistryNumber;
