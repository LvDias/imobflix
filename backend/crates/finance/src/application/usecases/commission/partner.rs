use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{CommissionDesk, CommissionDetails};
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Commission, Entry, EntryData, Partner, PartnerData};
use crate::enterprise::value_objects::{
    EntryGroup, EntryOrigin, EntryStatus, Frequency, PaymentMethod,
};

#[derive(Clone)]
pub enum PartnerStep {
    /// Records the partner, or changes what was recorded.
    Save {
        partner: PartnerData,
        category_id: Uuid,
        date: Date,
    },
    Remove,
    PassOn {
        date: Date,
        account_id: Option<Uuid>,
    },
    UndoPassing,
}

#[derive(Clone)]
pub struct ChangePartnerRequest {
    pub id: Uuid,
    pub version: i32,
    pub step: PartnerStep,
}

pub struct ChangePartnerResponse {
    pub data: CommissionDetails,
}

pub struct ChangePartnerUseCase {
    desk: CommissionDesk,
}

impl ChangePartnerUseCase {
    pub fn new(desk: CommissionDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangePartnerRequest,
    ) -> Result<ChangePartnerResponse, UseCaseError> {
        actor.require_change()?;
        match self.change(actor, &request).await {
            // The same request may have been saved meanwhile, and then there is nothing left to do.
            Err(UseCaseError::Conflict(_)) => self.change(actor, &request).await?,
            result => result?,
        }
        Ok(ChangePartnerResponse {
            data: self.desk.read(actor, request.id).await?,
        })
    }

    async fn change(
        &self,
        actor: &Actor,
        request: &ChangePartnerRequest,
    ) -> Result<(), UseCaseError> {
        let (before, share) = self.find(actor, request.id).await?;
        let current = before.record().partner.clone().zip(share);
        let nothing = EntryBatch::new(actor);
        let (after, batch) = match (&request.step, current) {
            (PartnerStep::Remove, None) => return Ok(()),
            (PartnerStep::Remove, Some((_, share))) => {
                ensure_version(&before, request.version)?;
                ensure_waiting(&share)?;
                (before.without_partner(), nothing.remove(share))
            }
            (
                PartnerStep::Save {
                    partner,
                    category_id,
                    date,
                },
                current,
            ) => {
                let partner = Partner::new(partner.clone(), before.divisible_amount()?)?;
                if let Some((saved, share)) = &current
                    && *saved == partner
                    && (share.data().category_id, share.data().date) == (*category_id, *date)
                {
                    return Ok(());
                }
                ensure_version(&before, request.version)?;
                let chosen = (*category_id, *date);
                let batch = match current {
                    Some((_, share)) => {
                        ensure_waiting(&share)?;
                        let changed = self.changed(&share, &partner, chosen).await?;
                        nothing.update(share, changed)
                    }
                    None => {
                        let entry = self.created(actor, &before, &partner, chosen).await?;
                        nothing.create([entry])
                    }
                };
                (before.with_partner(partner)?, batch)
            }
            (PartnerStep::PassOn { .. } | PartnerStep::UndoPassing, None) => {
                before.divisible_amount()?;
                return Err(UseCaseError::Refused(
                    "Esta comissão não tem parceiro registrado.".into(),
                ));
            }
            (step, Some((partner, share))) => {
                before.divisible_amount()?;
                let planned_on = partner.planned_on.unwrap_or(share.data().date);
                let (data, planned_on) = match step {
                    PartnerStep::PassOn { date, account_id } => (
                        EntryData {
                            date: *date,
                            account_id: *account_id,
                            status: EntryStatus::Settled,
                            ..share.data().clone()
                        },
                        Some(planned_on),
                    ),
                    _ => (
                        EntryData {
                            date: planned_on,
                            account_id: None,
                            status: EntryStatus::Pending,
                            ..share.data().clone()
                        },
                        None,
                    ),
                };
                if data == *share.data() {
                    return Ok(());
                }
                ensure_version(&before, request.version)?;
                ensure_not_paired(&share)?;
                let changed = self.with_data(&share, data).await?;
                let partner = Partner {
                    planned_on,
                    ..partner
                };
                (
                    before.with_partner(partner)?,
                    nothing.update(share, changed),
                )
            }
        };
        self.desk.save(actor, &before, &after, &batch, None).await
    }

    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<(Commission, Option<Entry>), UseCaseError> {
        let (commission, _) = self.desk.find(actor, id).await?;
        let entries = self
            .desk
            .commission_repository
            .entries_of(actor.workspace_id(), &[id])
            .await?;
        let share = entries
            .into_iter()
            .find(|entry| entry.data().origin == EntryOrigin::CommissionShare(id));
        Ok((commission, share))
    }

    async fn created(
        &self,
        actor: &Actor,
        commission: &Commission,
        partner: &Partner,
        (category_id, date): (Uuid, Date),
    ) -> Result<Entry, UseCaseError> {
        let record = commission.record();
        let book_id = record.book_id.ok_or(UseCaseError::NotFound("commission"))?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await?;
        let description = self
            .desk
            .description(actor, commission, "Repasse da comissão")
            .await;
        let entry = Entry::new(
            &catalog,
            EntryData {
                date,
                description,
                category_id,
                subcategory_id: None,
                payment_method: PaymentMethod::Other,
                account_id: None,
                card_id: None,
                amount: partner.share,
                status: EntryStatus::Pending,
                frequency: Frequency::Once,
                note: None,
                external_reference: None,
                origin: EntryOrigin::CommissionShare(record.id),
                transfer_id: None,
                invoice_payment_id: None,
            },
        )?;
        ensure_expense(entry)
    }

    async fn changed(
        &self,
        share: &Entry,
        partner: &Partner,
        (category_id, date): (Uuid, Date),
    ) -> Result<Entry, UseCaseError> {
        let data = share.data();
        let data = EntryData {
            date,
            category_id,
            subcategory_id: data
                .subcategory_id
                .filter(|_| data.category_id == category_id),
            amount: partner.share,
            ..data.clone()
        };
        ensure_expense(self.with_data(share, data).await?)
    }

    async fn with_data(&self, share: &Entry, data: EntryData) -> Result<Entry, UseCaseError> {
        let catalog = self
            .desk
            .entry_repository
            .catalog(share.workspace_id(), share.book_id())
            .await?;
        share.changed(&catalog, share.version(), data)
    }
}

fn ensure_version(commission: &Commission, version: i32) -> Result<(), UseCaseError> {
    if commission.record().version == version {
        return Ok(());
    }
    Err(UseCaseError::Conflict("commission".into()))
}

fn ensure_waiting(share: &Entry) -> Result<(), UseCaseError> {
    if share.data().status == EntryStatus::Settled {
        return Err(UseCaseError::Refused(
            "Este valor já foi repassado. Desfaça o repasse para alterar.".into(),
        ));
    }
    ensure_not_paired(share)
}

fn ensure_not_paired(share: &Entry) -> Result<(), UseCaseError> {
    if share.data().transfer_id.is_some() {
        return Err(UseCaseError::Refused(
            "Este gasto está pareado com um lançamento de outro livro. Desfaça o par primeiro."
                .into(),
        ));
    }
    Ok(())
}

fn ensure_expense(entry: Entry) -> Result<Entry, UseCaseError> {
    if entry.group() == EntryGroup::Expense {
        return Ok(entry);
    }
    Err(UseCaseError::validation(
        "category",
        "Escolha uma categoria de Gasto.",
    ))
}

#[cfg(test)]
mod tests;
