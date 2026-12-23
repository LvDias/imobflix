#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingDealField {
    PropertyTitle,
    ValueCents,
    Fee,
    ClosedOn,
    Buyer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingPartyField {
    Document,
    Rg,
    Address,
    Restricted,
}
