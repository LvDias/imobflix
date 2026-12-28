use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(CandidateReason {
    WithoutAccount = "without_account",
    Pending = "pending",
    SameAmount = "same_amount",
    ChangedBefore = "changed_before",
});
