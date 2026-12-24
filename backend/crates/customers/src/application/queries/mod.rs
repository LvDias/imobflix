mod deal_query;
#[cfg(test)]
pub mod fakes;

pub use deal_query::{
    AssigneeFilter, BoardPage, CardLabel, DealCard, DealDetail, DealFilter, DealHold, DealQuery,
    DealSort, MissingParty, MissingToClose, NextAction, PartyDetail, SourceFilter,
};
