#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Numbers,
    Formula,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chart {
    Number,
    Bar,
    Line,
    Area,
    Donut,
    Table,
}

/// How the result of a formula is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Money,
    Number,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    FinanceResults,
    OpenDeals,
    ClosedDeals,
    LostDeals,
    Customers,
    Properties,
    RentalMonth,
    CreditCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Income,
    Expense,
    Result,
    Balance,
    Count,
    Value,
    ToReceive,
    Late,
    ToTransfer,
    Fee,
    ToPay,
    Available,
}

/// None of them is a person: a card never says how much each colleague did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grouping {
    Month,
    Category,
    Stage,
    Reason,
    Origin,
    Status,
    Purpose,
    PropertyCategory,
}
