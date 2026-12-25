use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(StatementFormat {
    Ofx = "ofx",
    Csv = "csv",
});

text_enum!(SimilarKind {
    AwaitedCommission = "awaited_commission",
    Invoice = "invoice",
    Charge = "charge",
    Loan = "loan",
    Other = "other",
});

text_enum!(LineSituation {
    New = "new",
    AlreadyImported = "already_imported",
    Similar = "similar",
    Error = "error",
});
