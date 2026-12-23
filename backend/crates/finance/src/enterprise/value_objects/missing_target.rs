use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(MissingTarget {
    NoCompleteMonth = "no_complete_month",
    NoRecentExpense = "no_recent_expense",
});
