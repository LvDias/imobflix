use std::collections::HashSet;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::StatementImportDesk;
use crate::application::action::Action;
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::StatementConfirmation;
use crate::enterprise::entities::{
    BookCatalog, CheckedLine, Entry, EntryData, ImportedLine, StatementHistory, StatementImport,
    StatementLine,
};
use crate::enterprise::value_objects::{
    Amount, EntryOrigin, EntryStatus, Frequency, LineSituation, PaymentMethod,
};

pub struct ChosenLine {
    pub number: usize,
    pub situation: LineSituation,
    pub category_id: Option<Uuid>,
    /// The awaited commission that the person saw beside the line and says it is.
    pub settles: Option<Uuid>,
}

pub struct ConfirmStatementImportRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub lines: Vec<ChosenLine>,
    pub now: OffsetDateTime,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ConfirmedStatement {
    pub entries: usize,
    pub settled: usize,
    pub newest_on: Date,
}

#[derive(Debug)]
pub struct ConfirmStatementImportResponse {
    pub data: ConfirmedStatement,
}

pub struct ConfirmStatementImportUseCase {
    desk: StatementImportDesk,
}

impl ConfirmStatementImportUseCase {
    pub fn new(desk: StatementImportDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConfirmStatementImportRequest,
    ) -> Result<ConfirmStatementImportResponse, UseCaseError> {
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let action = Action::new(actor, "statement_import.confirm", request.id);
        let entry_list = &self.desk.entry_list_repository;
        let ids = match entry_list.registered_by(&action).await? {
            Some(ids) => ids,
            None => match self.confirm(actor, &request, &action).await {
                Ok(ids) => ids,
                Err(error) => entry_list.registered_by(&action).await?.ok_or(error)?,
            },
        };
        let entries = self
            .desk
            .entry_repository
            .find(workspace_id, book_id, &ids)
            .await?;
        let newest_on = entries
            .iter()
            .map(|entry| entry.data().date)
            .max()
            .filter(|_| entries.len() == ids.len())
            .ok_or(UseCaseError::NotFound("statement import"))?;
        let settled = entries
            .iter()
            .filter(|entry| matches!(entry.data().origin, EntryOrigin::Commission(_)))
            .count();
        Ok(ConfirmStatementImportResponse {
            data: ConfirmedStatement {
                entries: entries.len() - settled,
                settled,
                newest_on,
            },
        })
    }

    async fn confirm(
        &self,
        actor: &Actor,
        request: &ConfirmStatementImportRequest,
        action: &Action,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let repository = &self.desk.statement_import_repository;
        let statement = self
            .desk
            .find(actor, request.book_id, request.id, request.now)
            .await?;
        let history = repository.history(&statement).await?;
        let checked = statement.checked(&history);
        let lines = chosen_lines(&statement, &request.lines)?;
        let changed = request
            .lines
            .iter()
            .filter(|chosen| {
                let line = checked[chosen.number - 1];
                let is_suggested = |id| suggested(&history, line, id).is_some();
                line.situation != chosen.situation || !chosen.settles.is_none_or(is_suggested)
            })
            .count();
        if changed > 0 {
            return Err(changed_meanwhile(changed));
        }
        let catalog = self
            .desk
            .entry_repository
            .catalog(statement.workspace_id, statement.book_id)
            .await?;
        let mut batch = EntryBatch::new(actor);
        let mut imported = Vec::new();
        for (index, (line, chosen)) in lines.into_iter().zip(&request.lines).enumerate() {
            let awaited = chosen
                .settles
                .and_then(|id| suggested(&history, checked[chosen.number - 1], id));
            let (entry, cents) = match awaited {
                Some(awaited) => settled(&catalog, &statement, line, chosen, index, awaited)?,
                None => entry(&catalog, &statement, line, chosen, index)?,
            };
            if let Some(bank_id) = &line.bank_id {
                imported.push(ImportedLine {
                    entry_id: entry.id(),
                    bank_id: bank_id.clone(),
                    date: entry.data().date,
                    cents,
                });
            }
            batch = match awaited {
                Some(awaited) => batch.update(awaited.clone(), entry),
                None => batch.create([entry]),
            };
        }
        let event = audit::created(
            actor,
            FinanceEntity::StatementImport,
            statement.id,
            vec![
                AuditField::shown("book_id", statement.book_id.to_string()),
                AuditField::shown("account_id", statement.account_id.to_string()),
                AuditField::shown("format", statement.format.as_str()),
                AuditField::shown("entries", Value::from(batch.created().len())),
                AuditField::shown("settled", Value::from(batch.updated().len())),
            ],
        )?;
        repository
            .confirm(&StatementConfirmation {
                statement: &statement,
                known_history: &history,
                batch: &batch,
                imported: &imported,
                action,
                event: &event,
                now: request.now,
            })
            .await
    }
}

fn chosen_lines<'a>(
    statement: &'a StatementImport,
    chosen: &[ChosenLine],
) -> Result<Vec<&'a StatementLine>, UseCaseError> {
    if chosen.is_empty() {
        return Err(UseCaseError::validation(
            "lines",
            "Selecione ao menos uma linha.",
        ));
    }
    let mut seen = HashSet::new();
    chosen
        .iter()
        .enumerate()
        .map(|(index, chosen)| {
            chosen
                .number
                .checked_sub(1)
                .and_then(|position| statement.lines.get(position))
                .filter(|_| seen.insert(chosen.number))
                .ok_or_else(|| {
                    UseCaseError::validation(
                        &format!("lines[{index}].number"),
                        "Escolha cada linha do arquivo uma vez.",
                    )
                })
        })
        .collect()
}

/// Never taken from the request: only the entry that this reading of the book suggests for the line.
fn suggested(history: &StatementHistory, line: CheckedLine, id: Uuid) -> Option<&Entry> {
    line.similar.filter(|similar| *similar == id)?;
    let mut entries = history.entries.iter();
    entries.find(|entry| entry.id() == id && entry.is_awaited_commission())
}

fn changed_meanwhile(lines: usize) -> UseCaseError {
    UseCaseError::Refused(if lines == 1 {
        "1 linha mudou de situação. Confira e importe de novo.".into()
    } else {
        format!("{lines} linhas mudaram de situação. Confira e importe de novo.")
    })
}

fn settled(
    catalog: &BookCatalog,
    statement: &StatementImport,
    line: &StatementLine,
    chosen: &ChosenLine,
    index: usize,
    awaited: &Entry,
) -> Result<(Entry, i64), UseCaseError> {
    if chosen.category_id.is_some() {
        return Err(UseCaseError::validation(
            &format!("lines[{index}].category"),
            "Deixe sem categoria: vale a da comissão.",
        ));
    }
    let movement = line
        .movement()
        .ok_or_else(|| UseCaseError::Conflict("statement import".into()))?;
    let data = EntryData {
        date: movement.date,
        account_id: Some(statement.account_id),
        status: EntryStatus::Settled,
        ..awaited.data().clone()
    };
    let entry = awaited.changed(catalog, awaited.version(), data)?;
    Ok((entry, movement.cents))
}

fn entry(
    catalog: &BookCatalog,
    statement: &StatementImport,
    line: &StatementLine,
    chosen: &ChosenLine,
    index: usize,
) -> Result<(Entry, i64), UseCaseError> {
    let can_enter = matches!(
        chosen.situation,
        LineSituation::New | LineSituation::Similar
    );
    let movement = line.movement().filter(|_| can_enter).ok_or_else(|| {
        UseCaseError::validation(
            &format!("lines[{index}].situation"),
            "Esta linha não pode ser importada.",
        )
    })?;
    let on_category =
        |message: &str| UseCaseError::validation(&format!("lines[{index}].category"), message);
    let category_id = chosen
        .category_id
        .ok_or_else(|| on_category("Escolha a categoria."))?;
    let data = EntryData {
        date: movement.date,
        description: line.description.clone(),
        category_id,
        subcategory_id: None,
        payment_method: PaymentMethod::Other,
        account_id: Some(statement.account_id),
        card_id: None,
        amount: Amount::new("amount", movement.cents.abs())?,
        status: EntryStatus::Settled,
        frequency: Frequency::Once,
        note: None,
        external_reference: None,
        origin: EntryOrigin::Statement,
        transfer_id: None,
        invoice_payment_id: None,
    };
    let entry = Entry::new(catalog, data).map_err(|error| match error {
        UseCaseError::Validation {
            field: Some(field),
            message,
        } if field == "category" => on_category(&message),
        error => error,
    })?;
    if entry.group().brings_money_in() != (movement.cents > 0) {
        return Err(on_category(if movement.cents > 0 {
            "Escolha uma categoria de Receita, Resgate ou Aporte."
        } else {
            "Escolha uma categoria de Gasto, Investimento ou Retirada."
        }));
    }
    Ok((entry, movement.cents))
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::date;

    use super::*;
    use crate::application::usecases::statement_import::scene::{NOW, OFX, Scene, field, status};
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::cents;

    #[tokio::test]
    async fn the_chosen_lines_become_settled_entries_once() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let lines = || {
            vec![
                scene.line(1, EntryGroup::Income),
                scene.line(2, EntryGroup::Expense),
            ]
        };
        let confirmed = scene.confirm(id, lines()).await.unwrap();
        let expected = ConfirmedStatement {
            entries: 2,
            settled: 0,
            newest_on: date!(2026 - 12 - 22),
        };
        assert_eq!(confirmed, expected);
        assert_eq!(scene.confirm(id, lines()).await.unwrap(), expected);

        let entries = scene.entries.entries();
        assert_eq!(entries.len(), 2);
        let data = entries[0].data();
        assert_eq!(data.date, date!(2026 - 12 - 21));
        assert_eq!(data.description, "Pix recebido");
        assert_eq!(data.amount, cents(150_000));
        assert_eq!(data.status, EntryStatus::Settled);
        assert_eq!(data.account_id, Some(scene.company.account));
        assert_eq!(data.origin, EntryOrigin::Statement);
        assert_eq!(entries[1].group(), EntryGroup::Expense);
        assert_eq!(scene.entries.events().len(), 2);
        let events = scene.statements.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["changes"]["entries"], 2);
        assert!(scene.statements.statements().is_empty());
    }

    #[tokio::test]
    async fn the_same_file_again_has_only_lines_already_imported() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let lines = vec![
            scene.line(1, EntryGroup::Contribution),
            scene.line(2, EntryGroup::Withdrawal),
            scene.line(3, EntryGroup::Investment),
        ];
        scene.confirm(id, lines).await.unwrap();
        let again = scene.upload(OFX).await.unwrap();
        assert!(
            again
                .checked
                .iter()
                .all(|line| line.situation == LineSituation::AlreadyImported)
        );
        let line = ChosenLine {
            situation: LineSituation::AlreadyImported,
            ..scene.line(1, EntryGroup::Income)
        };
        let refused = scene.confirm(again.statement.id, vec![line]).await;
        assert_eq!(field(refused).as_deref(), Some("lines[0].situation"));
        assert_eq!(scene.entries.entries().len(), 3);
    }

    #[tokio::test]
    async fn each_direction_takes_only_its_groups() {
        let scene = Scene::new();
        for group in EntryGroup::ALL {
            for (number, comes_in) in [(1, true), (2, false)] {
                let scene = Scene::new();
                let id = scene.upload(OFX).await.unwrap().statement.id;
                let confirmed = scene.confirm(id, vec![scene.line(number, *group)]).await;
                if group.brings_money_in() == comes_in {
                    assert!(confirmed.is_ok(), "{group:?} {number}");
                } else {
                    assert_eq!(field(confirmed).as_deref(), Some("lines[0].category"));
                    assert!(scene.entries.entries().is_empty());
                }
            }
        }
        let id = scene.upload(OFX).await.unwrap().statement.id;
        for category_id in [None, Some(scene.personal.category(EntryGroup::Expense))] {
            let without = ChosenLine {
                category_id,
                ..scene.line(2, EntryGroup::Expense)
            };
            let lines = vec![scene.line(1, EntryGroup::Income), without];
            let refused = scene.confirm(id, lines).await;
            assert_eq!(field(refused).as_deref(), Some("lines[1].category"));
        }
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn a_line_that_changed_since_the_preview_stops_everything() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let typed = EntryData {
            date: date!(2026 - 12 - 24),
            amount: cents(20_000),
            ..scene.company.entry(EntryGroup::Expense)
        };
        scene.store(&scene.company, typed).await;
        let lines = || {
            vec![
                scene.line(1, EntryGroup::Income),
                scene.line(2, EntryGroup::Expense),
            ]
        };
        let Err(UseCaseError::Refused(message)) = scene.confirm(id, lines()).await else {
            panic!("a changed line was accepted");
        };
        assert_eq!(
            message,
            "1 linha mudou de situação. Confira e importe de novo."
        );
        assert_eq!(scene.entries.entries().len(), 1);

        let mut seen = lines();
        seen[1].situation = LineSituation::Similar;
        assert_eq!(scene.confirm(id, seen).await.unwrap().entries, 2);
        assert_eq!(scene.entries.entries().len(), 3);
    }

    #[tokio::test]
    async fn refuses_no_line_an_unknown_one_and_one_chosen_twice() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        assert_eq!(
            field(scene.confirm(id, vec![]).await).as_deref(),
            Some("lines")
        );
        for numbers in [[1, 0], [1, 4], [1, 1], [1, usize::MAX]] {
            let lines = numbers.map(|number| scene.line(number, EntryGroup::Income));
            let refused = scene.confirm(id, lines.into()).await;
            assert_eq!(field(refused).as_deref(), Some("lines[1].number"));
        }
    }

    #[tokio::test]
    async fn an_expired_preview_or_one_of_someone_else_is_not_there() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let use_case = ConfirmStatementImportUseCase::new(scene.desk.clone());
        let request = |book_id, now| ConfirmStatementImportRequest {
            book_id,
            id,
            lines: vec![scene.line(1, EntryGroup::Income)],
            now,
        };
        let company = scene.company.book.book_id;
        let personal = scene.personal.book.book_id;
        let expired = NOW + Duration::hours(24);
        for (person, book_id, now) in [
            (&scene.owner, company, expired),
            (&scene.owner, personal, NOW),
            (&scene.company_member, company, NOW),
            (&scene.company_member, personal, NOW),
        ] {
            let refused = use_case.handle(person, request(book_id, now)).await;
            assert_eq!(status(refused), 404);
        }
        let done = use_case.handle(&scene.owner, request(company, NOW)).await;
        assert_eq!(status(done), 200);
        let elsewhere = use_case.handle(&scene.owner, request(personal, NOW)).await;
        assert_eq!(status(elsewhere), 404);
    }

    fn awaited(scene: &Scene) -> EntryData {
        EntryData {
            date: date!(2026 - 11 - 10),
            amount: cents(150_000),
            status: EntryStatus::Pending,
            origin: EntryOrigin::Commission(Uuid::now_v7()),
            ..scene.company.entry(EntryGroup::Income)
        }
    }

    #[tokio::test]
    async fn a_line_that_is_an_awaited_commission_settles_it_and_creates_nothing() {
        for (others, newest_on) in [(1, date!(2026 - 12 - 22)), (0, date!(2026 - 12 - 21))] {
            let scene = Scene::new();
            let before = scene.store(&scene.company, awaited(&scene)).await;
            let id = scene.upload(OFX).await.unwrap().statement.id;
            let lines = || {
                let mut lines = vec![scene.settling(1, before.id())];
                lines.extend((0..others).map(|_| scene.line(2, EntryGroup::Expense)));
                lines
            };
            let expected = ConfirmedStatement {
                entries: others,
                settled: 1,
                newest_on,
            };
            for _ in 0..2 {
                assert_eq!(scene.confirm(id, lines()).await.unwrap(), expected);
            }
            let entries = scene.entries.entries();
            assert_eq!(entries.len(), 1 + others);
            let after = entries.iter().find(|entry| entry.id() == before.id());
            let settled = EntryData {
                date: date!(2026 - 12 - 21),
                status: EntryStatus::Settled,
                account_id: Some(scene.company.account),
                ..before.data().clone()
            };
            assert!(*after.unwrap().data() == settled);
            let changes = scene.statements.events()[0].payload["changes"].clone();
            assert_eq!(
                (&changes["entries"], &changes["settled"]),
                (&others.into(), &1.into())
            );

            let again = scene.upload(OFX).await.unwrap();
            assert_eq!(again.checked[0].situation, LineSituation::AlreadyImported);
        }
    }

    #[tokio::test]
    async fn only_the_commission_suggested_for_the_line_is_settled() {
        let scene = Scene::new();
        let of_company = scene.store(&scene.company, awaited(&scene)).await.id();
        let of_another_book = EntryData {
            category_id: scene.personal.category(EntryGroup::Income),
            ..awaited(&scene)
        };
        let of_another_book = scene.store(&scene.personal, of_another_book).await.id();
        // The next one, with the same amount: only the nearest is suggested.
        let further = EntryData {
            date: date!(2026 - 10 - 31),
            ..awaited(&scene)
        };
        let further = scene.store(&scene.company, further).await.id();
        let typed = EntryData {
            date: date!(2026 - 12 - 22),
            amount: cents(20_000),
            ..scene.company.entry(EntryGroup::Expense)
        };
        let typed = scene.store(&scene.company, typed).await.id();
        let before = scene.entries.entries();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        for (number, sent) in [
            (1, of_another_book),
            (1, further),
            (1, Uuid::now_v7()),
            (2, typed),
            (2, of_company),
            (3, of_company),
        ] {
            let Err(UseCaseError::Refused(message)) =
                scene.confirm(id, vec![scene.settling(number, sent)]).await
            else {
                panic!("{number} settled what was not suggested");
            };
            assert_eq!(
                message,
                "1 linha mudou de situação. Confira e importe de novo."
            );
        }
        let with_category = ChosenLine {
            category_id: Some(scene.company.category(EntryGroup::Income)),
            ..scene.settling(1, of_company)
        };
        let refused = scene.confirm(id, vec![with_category]).await;
        assert_eq!(field(refused).as_deref(), Some("lines[0].category"));
        assert_eq!(scene.entries.entries(), before);
    }

    #[tokio::test]
    async fn one_commission_in_two_lines_stops_everything() {
        let scene = Scene::new();
        let before = scene.store(&scene.company, awaited(&scene)).await;
        let twice = OFX.replace("-200.00", "1500.00");
        let id = scene.upload(&twice).await.unwrap().statement.id;
        let lines = [1, 2].map(|number| scene.settling(number, before.id()));
        let refused = scene.confirm(id, lines.into()).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        assert_eq!(scene.entries.entries(), [before]);
    }
}
