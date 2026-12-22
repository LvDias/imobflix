use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(BudgetStatus {
    WithinLimit = "within_limit",
    Attention = "attention",
    Exceeded = "exceeded",
});
