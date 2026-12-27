use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::LoanDesk;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::LoanPaymentChange;
use crate::enterprise::entities::Loan;

pub struct UndoLoanPaymentRequest {
    pub book_id: Uuid,
    pub loan_id: Uuid,
    pub payment_id: Uuid,
}

pub struct UndoLoanPaymentResponse {
    pub data: Loan,
}

pub struct UndoLoanPaymentUseCase {
    desk: LoanDesk,
}

impl UndoLoanPaymentUseCase {
    pub fn new(desk: LoanDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoLoanPaymentRequest,
    ) -> Result<UndoLoanPaymentResponse, UseCaseError> {
        actor.require_change()?;
        let positions = &self.desk.positions;
        let before = positions
            .find(actor, request.book_id, request.loan_id)
            .await?;
        let last = self
            .desk
            .payment_repository
            .last(actor.workspace_id(), before.book_id(), before.id(), 1)
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("loan payment"))?;
        if last.id != request.payment_id {
            return Err(UseCaseError::Refused(
                "Só a última parcela registrada pode ser desfeita.".into(),
            ));
        }
        let after = before.payment_undone(&last)?;
        let entry = positions
            .entry_repository
            .find(actor.workspace_id(), before.book_id(), &[last.entry_id])
            .await?
            .pop()
            .ok_or_else(|| UseCaseError::Conflict("entry".into()))?;
        if entry.data().transfer_id.is_some() {
            return Err(UseCaseError::Refused(
                "Este gasto está pareado com um lançamento de outro livro. Desfaça o par primeiro."
                    .into(),
            ));
        }
        let batch = EntryBatch::new(actor).remove(entry);
        let payment = LoanPaymentChange::Undone(last);
        self.desk
            .save(actor, before, &after, payment, batch)
            .await?;
        Ok(UndoLoanPaymentResponse { data: after })
    }
}
