use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(AssetKind {
    Property = "property",
    Vehicle = "vehicle",
    Equipment = "equipment",
    Other = "other",
});
