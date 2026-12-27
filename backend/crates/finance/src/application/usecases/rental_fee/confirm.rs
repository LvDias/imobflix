use shared_kernel::{Actor, UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::{RentalFeeDesk, RentalFeeDetails, changed};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{
    Book, EarnedFee, Entry, EntryData, InstallmentPart, RentalFee, SimilarIncome,
};
use crate::enterprise::value_objects::{
    Amount, BookKind, EntryGroup, EntryOrigin, EntryStatus, Frequency, PaymentMethod,
    RentalFeeStatus,
};

pub struct ConfirmRentalFeeRequest {
    pub id: Uuid,
    pub book_id: Uuid,
    pub category_id: Uuid,
    pub account_id: Option<Uuid>,
    pub date: Date,
    /// The one that the person saw.
    pub amount: Amount,
    /// The income the person saw and said that is other money.
    pub similar_income_id: Option<Uuid>,
    pub now: OffsetDateTime,
}

pub enum ConfirmRentalFeeResponse {
    Confirmed(Box<RentalFeeDetails>),
    /// Nothing was saved: the money may already be in the book.
    SimilarIncome(SimilarIncome),
}

pub struct ConfirmRentalFeeUseCase {
    desk: RentalFeeDesk,
}

impl ConfirmRentalFeeUseCase {
    pub fn new(desk: RentalFeeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConfirmRentalFeeRequest,
    ) -> Result<ConfirmRentalFeeResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.desk.book_access.open(actor, request.book_id).await?;
        if book.kind() != BookKind::Business {
            return Err(UseCaseError::validation(
                "book",
                "Escolha um livro da empresa.",
            ));
        }
        let action = Action::new(actor, "rental_fee.confirm", request.id);
        if !self.is_done(actor, &request, &action).await? {
            let similar = self.confirm(actor, &request, &action).await;
            if !matches!(similar, Ok(None))
                && !self.is_done(actor, &request, &action).await?
                && let Some(similar) = similar?
            {
                return Ok(ConfirmRentalFeeResponse::SimilarIncome(similar));
            }
        }
        let details = self.desk.read(actor, request.id).await?;
        Ok(ConfirmRentalFeeResponse::Confirmed(Box::new(details)))
    }

    /// The answer that was lost on the way, sent again. One that went back to the review is not done any more, nor one
    /// that somebody else confirmed after that in another book.
    async fn is_done(
        &self,
        actor: &Actor,
        request: &ConfirmRentalFeeRequest,
        action: &Action,
    ) -> Result<bool, UseCaseError> {
        let registered = self.desk.entry_list_repository.registered_by(action);
        if registered.await?.is_none() {
            return Ok(false);
        }
        let (fee, _) = self.desk.find(actor, action.id).await?;
        let record = fee.record();
        Ok(record.book_id == Some(request.book_id)
            && matches!(
                record.status,
                RentalFeeStatus::Confirmed | RentalFeeStatus::Issue
            ))
    }

    async fn confirm(
        &self,
        actor: &Actor,
        request: &ConfirmRentalFeeRequest,
        action: &Action,
    ) -> Result<Option<SimilarIncome>, UseCaseError> {
        if request.date > clock::business_date(request.now) {
            return Err(UseCaseError::validation(
                "date",
                "Escolha um dia que já passou, ou hoje.",
            ));
        }
        let (before, books) = self.desk.find(actor, request.id).await?;
        let after = before.confirmed(Some(request.book_id), request.amount.cents(), request.now)?;
        let (earned, resolved) = self.earned_alone(&before, &books).await?;
        if earned.amount_cents != request.amount.cents() {
            return Err(changed());
        }
        let entry = self.entry(actor, request, &earned).await?;
        let left = self.left_in_the_book(&before, &resolved, &books).await?;
        let nearest = self
            .similar_income(request, &before, &earned, &left)
            .await?;
        // One question at a time: the answer to one also says that the ones before it are other money.
        let left = left.iter().map(|entry| SimilarIncome::of(entry, 1));
        let questions: Vec<SimilarIncome> = left.chain(nearest).collect();
        let answered = questions
            .iter()
            .position(|similar| request.similar_income_id == Some(similar.id));
        let next = answered.map_or(0, |answered| answered + 1);
        if let Some(similar) = questions.into_iter().nth(next) {
            return Ok(Some(similar));
        }
        let batch = EntryBatch::new(actor).create([entry]);
        self.desk
            .save(actor, &before, &after, &batch, Some(action))
            .await?;
        Ok(None)
    }

    /// A receipt removed and recorded again is another record, so while the first one is confirmed with an amount
    /// that is not the one of now, the same month would enter twice. Nobody is told of one in a book they do not open.
    /// With it, the reviews of the same month and kind that a person resolved after their record was removed.
    async fn earned_alone(
        &self,
        fee: &RentalFee,
        books: &[Book],
    ) -> Result<(EarnedFee, Vec<Uuid>), UseCaseError> {
        let record = fee.record();
        let mut fees = self
            .desk
            .rental_fee_repository
            .confirmed_of_rental(record.workspace_id, record.rental_id)
            .await?;
        fees.push(fee.clone());
        let mut earned = self.desk.earned(record.workspace_id, &fees).await?;
        let mine = earned.remove(&record.record_id).ok_or_else(changed)?;
        fees.pop();
        let is_wrong = |other: &RentalFee| {
            let now = earned.get(&other.record().record_id);
            other.record().amount_cents != Some(now.map_or(0, |now| now.amount_cents))
        };
        let is_seen = |other: &RentalFee| {
            let book_id = other.record().book_id;
            book_id.is_none_or(|id| books.iter().any(|book| book.id() == id))
        };
        let mut wrong = fees.iter().filter(|other| is_wrong(other)).peekable();
        if wrong.peek().is_none() {
            let is_same = |other: &&RentalFee| {
                let removed = earned.get(&other.record().record_id);
                other.record().amount_cents == Some(0)
                    && removed.is_some_and(|it| (it.month, it.kind) == (mine.month, mine.kind))
            };
            let resolved = fees.iter().filter(is_same).map(|other| other.record().id);
            let resolved = resolved.collect();
            return Ok((mine, resolved));
        }
        if wrong.any(is_seen) {
            let told = "Antes, resolva a pendência desta locação: outra taxa dela foi confirmada com um valor que mudou.";
            return Err(UseCaseError::Refused(told.into()));
        }
        Err(hidden())
    }

    /// What was resolved without removing its entry. The same month would enter twice whatever the amount, the day
    /// or the book, so it is always asked about.
    async fn left_in_the_book(
        &self,
        fee: &RentalFee,
        resolved: &[Uuid],
        books: &[Book],
    ) -> Result<Vec<Entry>, UseCaseError> {
        if resolved.is_empty() {
            return Ok(Vec::new());
        }
        let left = self
            .desk
            .rental_fee_repository
            .live_entries(fee.record().workspace_id, resolved)
            .await?;
        let is_seen = |entry: &Entry| books.iter().any(|book| book.id() == entry.book_id());
        match left.iter().all(is_seen) {
            true => Ok(left),
            false => Err(hidden()),
        }
    }

    async fn entry(
        &self,
        actor: &Actor,
        request: &ConfirmRentalFeeRequest,
        earned: &EarnedFee,
    ) -> Result<Entry, UseCaseError> {
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), request.book_id)
            .await?;
        let entry = Entry::new(
            &catalog,
            EntryData {
                date: request.date,
                description: earned.description(),
                category_id: request.category_id,
                subcategory_id: None,
                payment_method: PaymentMethod::Other,
                account_id: request.account_id,
                card_id: None,
                amount: request.amount,
                status: EntryStatus::Settled,
                frequency: Frequency::Once,
                note: None,
                external_reference: None,
                origin: EntryOrigin::RentalFee(request.id),
                transfer_id: None,
                invoice_payment_id: None,
            },
        )?;
        if entry.group() != EntryGroup::Income {
            return Err(UseCaseError::validation(
                "category",
                "Escolha uma categoria de Receita.",
            ));
        }
        Ok(entry)
    }

    async fn similar_income(
        &self,
        request: &ConfirmRentalFeeRequest,
        fee: &RentalFee,
        earned: &EarnedFee,
        left: &[Entry],
    ) -> Result<Option<SimilarIncome>, UseCaseError> {
        let (day, amount) = (request.date, request.amount);
        let within_days = earned.kind.similar_within_days();
        let margin = Duration::days(within_days);
        let entries = self
            .desk
            .rental_fee_repository
            .income_like(
                fee.record().workspace_id,
                request.book_id,
                fee.record().rental_id,
                amount,
                (day.saturating_sub(margin), day.saturating_add(margin)),
            )
            .await?;
        let part = InstallmentPart { date: day, amount };
        let others = entries
            .iter()
            .filter(|entry| left.iter().all(|asked| asked.id() != entry.id()));
        Ok(SimilarIncome::nearest(&[part], others, within_days))
    }
}

/// Nothing of a book that this person does not open.
fn hidden() -> UseCaseError {
    UseCaseError::Refused(
        "Esta taxa não pode ser confirmada agora. Fale com o titular da conta.".into(),
    )
}
