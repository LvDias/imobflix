use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(CommissionStatus {
    ToReview = "to_review",
    Discarded = "discarded",
    Confirmed = "confirmed",
    Issue = "issue",
    Resolved = "resolved",
    Reopened = "reopened",
});

text_enum!(CommissionIssue {
    Received = "received",
    Transfer = "transfer",
    PassedOn = "passed_on",
});
