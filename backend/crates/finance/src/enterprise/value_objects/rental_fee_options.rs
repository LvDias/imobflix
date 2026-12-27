use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(RentalFeeStatus {
    // Worth nothing before anybody answered.
    Cancelled = "cancelled",
    ToReview = "to_review",
    Discarded = "discarded",
    Confirmed = "confirmed",
    Issue = "issue",
});

text_enum!(RentalFeeKind {
    Administration = "administration",
    Brokerage = "brokerage",
});
