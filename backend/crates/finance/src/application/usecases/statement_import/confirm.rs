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
    BookCatalog, Entry, EntryData, ImportedLine, StatementImport, StatementLine,
};
use crate::enterprise::value_objects::{
    Amount, EntryOrigin, EntryStatus, Frequency, LineSituation, PaymentMethod,
};

pub struct ChosenLine {
    pub number: usize,
    pub situation: LineSituation,
    pub category_id: Option<Uuid>,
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
        Ok(ConfirmStatementImportResponse {
            data: ConfirmedStatement {
                entries: entries.len(),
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
            .filter(|chosen| checked[chosen.number - 1].situation != chosen.situation)
            .count();
        if changed > 0 {
            return Err(changed_meanwhile(changed));
        }
        let catalog = self
            .desk
            .entry_repository
            .catalog(statement.workspace_id, statement.book_id)
            .await?;
        let mut entries = Vec::with_capacity(lines.len());
        let mut imported = Vec::new();
        for (index, (line, chosen)) in lines.into_iter().zip(&request.lines).enumerate() {
            let (entry, cents) = entry(&catalog, &statement, line, chosen, index)?;
            if let Some(bank_id) = &line.bank_id {
                imported.push(ImportedLine {
                    entry_id: entry.id(),
                    bank_id: bank_id.clone(),
                    date: entry.data().date,
                    cents,
                });
            }
            entries.push(entry);
        }
        let event = audit::created(
            actor,
            FinanceEntity::StatementImport,
            statement.id,
            vec![
                AuditField::shown("book_id", statement.book_id.to_string()),
                AuditField::shown("account_id", statement.account_id.to_string()),
                AuditField::shown("format", statement.format.as_str()),
                AuditField::shown("entries", Value::from(entries.len())),
            ],
        )?;
        repository
            .confirm(&StatementConfirmation {
                statement: &statement,
                known_history: &history,
                batch: &EntryBatch::new(actor).create(entries),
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

fn changed_meanwhile(lines: usize) -> UseCaseError {
    UseCaseError::Refused(if lines == 1 {
        "1 linha mudou de situação. Confira e importe de novo.".into()
    } else {
        format!("{lines} linhas mudaram de situação. Confira e importe de novo.")
    })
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
}
