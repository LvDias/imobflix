use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::change::{Change, Found};
use super::{RentalDesk, RentalView, with_ids};
use crate::application::people::PropertyPeople;
use crate::application::repositories::traits::RentalMonthRepository;
use crate::enterprise::entities::{MonthControl, MonthLedger, Rental, RentalMonth, RentalTerms};
use crate::enterprise::value_objects::{ChargePayer, RentalEventKind};

pub struct CorrectRentalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
    pub terms: RentalTerms,
    pub ended_on: Option<Date>,
    pub confirms_new_ended_on: bool,
    pub condominium_fee_payer: Option<ChargePayer>,
    pub property_tax_payer: Option<ChargePayer>,
    /// The month that the amounts count from.
    pub amounts_from: Option<RentalMonth>,
}

pub struct CorrectRentalResponse {
    pub data: RentalView,
}

pub struct CorrectRentalUseCase {
    desk: RentalDesk,
    month_repository: Arc<dyn RentalMonthRepository>,
}

impl CorrectRentalUseCase {
    pub fn new(desk: RentalDesk, month_repository: Arc<dyn RentalMonthRepository>) -> Self {
        Self {
            desk,
            month_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectRentalRequest,
    ) -> Result<CorrectRentalResponse, UseCaseError> {
        let (property_id, id) = (request.property_id, request.id);
        let correction = correction(&self.desk, &*self.month_repository, actor, request).await?;
        let fields = correction.found.rental.changed_fields(&correction.after);
        let data = if fields.is_empty() {
            self.desk.view(actor, property_id, id).await?
        } else {
            let control = correction.ledger.map(|ledger| ledger.control);
            let change = Change {
                fields,
                people: correction.people,
                control: control.zip(correction.control).map(|(old, new)| [old, new]),
                ..Change::new(correction.after, RentalEventKind::Corrected)
            };
            self.desk.save(actor, correction.found, change).await?
        };
        Ok(CorrectRentalResponse { data })
    }
}

/// A correction that was checked and not saved.
pub(super) struct Correction<'a> {
    pub found: Found<'a>,
    pub people: PropertyPeople,
    pub after: Rental,
    pub ledger: Option<MonthLedger>,
    /// None when it stays as it is.
    pub control: Option<MonthControl>,
}

pub(super) async fn correction<'a>(
    desk: &'a RentalDesk,
    month_repository: &dyn RentalMonthRepository,
    actor: &'a Actor,
    request: CorrectRentalRequest,
) -> Result<Correction<'a>, UseCaseError> {
    let (property_id, id) = (request.property_id, request.id);
    let found = desk.found(actor, property_id, id).await?;
    let before = found.rental.record();
    // An old page is told so before anything about who is in it.
    if before.version != request.version {
        return Err(UseCaseError::Conflict("property rental".into()));
    }
    let there: Vec<Uuid> = before.terms.parties().map(|(_, id)| id).collect();
    let people = desk.people(actor, property_id, &there).await?;
    let terms = with_ids(&people, request.terms, Some(&before.terms))?;
    let terms = desk.with_shares(actor, terms, Some(&before.terms))?;
    let after = found.rental.corrected(
        request.version,
        terms,
        request.ended_on,
        request.confirms_new_ended_on,
        found.today,
    )?;
    // Read after the rental: a control that changes meanwhile moves its version, and nothing is saved.
    let ledger = month_repository
        .find_ledger(actor.workspace_id(), id)
        .await?;
    let control = MonthControl::corrected(
        ledger.as_ref(),
        [&found.rental, &after],
        [request.condominium_fee_payer, request.property_tax_payer],
        request.amounts_from,
        found.today,
    )?;
    Ok(Correction {
        found,
        people,
        after,
        ledger,
        control,
    })
}
