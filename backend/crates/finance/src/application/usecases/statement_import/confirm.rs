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
    BookCatalog, CheckedLine, Entry, EntryData, ImportedLine, Movement, StatementHistory,
    StatementImport, StatementLine,
};
use crate::enterprise::value_objects::{
    Amount, EntryOrigin, EntryStatus, Frequency, LineSituation, PaymentMethod,
};

pub struct ChosenLine {
    pub number: usize,
    pub situation: LineSituation,
    pub category_id: Option<Uuid>,
    /// The entry still Aguardando that the person saw beside the line and says it is.
    pub settles: Option<Uuid>,
    /// The awaited commission that the person looked for: the line came with another amount.
    pub settles_other: Option<SeenInstallment>,
}

/// expected is the amount on the screen when the person chose it.
#[derive(Clone, Copy)]
pub struct SeenInstallment {
    pub entry_id: Uuid,
    pub expected: i64,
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
    pub other_amounts: Vec<OtherAmount>,
}

/// Going back to Aguardando keeps the amount of the line: expected is what the person types again.
#[derive(Debug, PartialEq, Eq)]
pub struct OtherAmount {
    pub entry_id: Uuid,
    pub description: String,
    pub expected: i64,
    pub amount: i64,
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
        actor.require_change()?;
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
        let settled = settled_count(&request.lines, &entries);
        Ok(ConfirmStatementImportResponse {
            data: ConfirmedStatement {
                entries: entries.len() - settled,
                settled,
                newest_on,
                other_amounts: other_amounts(&request.lines, &entries),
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
        ensure_one_may_be_settled(&lines, &request.lines)?;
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
        let named = self.named(&statement, &request.lines).await?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(statement.workspace_id, statement.book_id)
            .await?;
        let mut batch = EntryBatch::new(actor);
        let mut imported = Vec::new();
        for (index, (line, chosen)) in lines.into_iter().zip(&request.lines).enumerate() {
            let awaited = match chosen.settles_other {
                Some(seen) => named.iter().find(|entry| entry.id() == seen.entry_id),
                None => chosen
                    .settles
                    .and_then(|id| suggested(&history, checked[chosen.number - 1], id)),
            };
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

    /// The write checks their versions again under the lock, so what changes meanwhile is a 409.
    async fn named(
        &self,
        statement: &StatementImport,
        lines: &[ChosenLine],
    ) -> Result<Vec<Entry>, UseCaseError> {
        let seen: Vec<SeenInstallment> =
            lines.iter().filter_map(|line| line.settles_other).collect();
        if seen.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = seen.iter().map(|seen| seen.entry_id).collect();
        let entries = self
            .desk
            .entry_repository
            .find(statement.workspace_id, statement.book_id, &ids)
            .await?;
        let is_as_seen = |seen: &SeenInstallment| {
            entries.iter().any(|entry| {
                entry.id() == seen.entry_id
                    && entry.data().amount.cents() == seen.expected
                    && entry.is_awaited_in(statement.account_id)
            })
        };
        if !seen.iter().all(is_as_seen) {
            return Err(UseCaseError::CommissionChanged);
        }
        Ok(entries)
    }
}

/// What the import creates comes from the statement. So may an entry that it settles, if it was imported before and went
/// back to Aguardando: only the request tells that one.
fn settled_count(lines: &[ChosenLine], saved: &[Entry]) -> usize {
    let said: HashSet<Uuid> = lines.iter().filter_map(|line| line.settles).collect();
    let is_settled = |entry: &&Entry| {
        entry.data().origin != EntryOrigin::Statement || said.contains(&entry.id())
    };
    saved.iter().filter(is_settled).count()
}

fn other_amounts(lines: &[ChosenLine], saved: &[Entry]) -> Vec<OtherAmount> {
    let seen = lines.iter().filter_map(|line| line.settles_other);
    seen.filter_map(|seen| {
        let entry = saved.iter().find(|entry| entry.id() == seen.entry_id)?;
        let amount = entry.data().amount.cents();
        (amount != seen.expected).then(|| OtherAmount {
            entry_id: seen.entry_id,
            description: entry.data().description.clone(),
            expected: seen.expected,
            amount,
        })
    })
    .collect()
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

fn ensure_one_may_be_settled(
    lines: &[&StatementLine],
    chosen: &[ChosenLine],
) -> Result<(), UseCaseError> {
    let mut taken: HashSet<Uuid> = chosen.iter().filter_map(|line| line.settles).collect();
    for (index, (line, chosen)) in lines.iter().zip(chosen).enumerate() {
        let Some(seen) = chosen.settles_other else {
            continue;
        };
        let message = if chosen.settles.is_some() {
            "Uma linha está com duas comissões escolhidas. Deixe só uma."
        } else if line.cents.is_some_and(|cents| cents < 0) {
            "Uma linha de saída está marcada como comissão. Só dinheiro que entrou pode ser comissão."
        } else if !taken.insert(seen.entry_id) {
            "A mesma comissão está escolhida em duas linhas. Deixe em uma só."
        } else {
            continue;
        };
        return Err(UseCaseError::validation(
            &format!("lines[{index}].settles_with_other_amount"),
            message,
        ));
    }
    Ok(())
}

/// Never taken from the request: only the entry that this reading of the book suggests for the line.
fn suggested(history: &StatementHistory, line: CheckedLine, id: Uuid) -> Option<&Entry> {
    line.similar.filter(|similar| *similar == id)?;
    let mut entries = history.entries.iter();
    entries.find(|entry| entry.id() == id && entry.is_awaited())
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
            "Deixe sem categoria: vale a que o lançamento já tem.",
        ));
    }
    let movement = importable(line, chosen, index)?;
    let data = EntryData {
        date: movement.date,
        amount: Amount::new(
            &format!("lines[{index}].settles_with_other_amount"),
            movement.cents.abs(),
        )?,
        account_id: Some(statement.account_id),
        status: EntryStatus::Settled,
        ..awaited.data().clone()
    };
    let entry = awaited.changed(catalog, awaited.version(), data)?;
    Ok((entry, movement.cents))
}

fn importable(
    line: &StatementLine,
    chosen: &ChosenLine,
    index: usize,
) -> Result<Movement, UseCaseError> {
    let can_enter = matches!(
        chosen.situation,
        LineSituation::New | LineSituation::Similar
    );
    line.movement().filter(|_| can_enter).ok_or_else(|| {
        UseCaseError::validation(
            &format!("lines[{index}].situation"),
            "Esta linha não pode ser importada.",
        )
    })
}

fn entry(
    catalog: &BookCatalog,
    statement: &StatementImport,
    line: &StatementLine,
    chosen: &ChosenLine,
    index: usize,
) -> Result<(Entry, i64), UseCaseError> {
    let movement = importable(line, chosen, index)?;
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
            other_amounts: vec![],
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
                other_amounts: vec![],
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

    fn typed(scene: &Scene, group: EntryGroup, amount: i64) -> EntryData {
        EntryData {
            date: date!(2026 - 12 - 20),
            amount: cents(amount),
            status: EntryStatus::Pending,
            origin: EntryOrigin::Manual,
            account_id: None,
            ..scene.company.entry(group)
        }
    }

    #[tokio::test]
    async fn a_line_that_is_an_entry_still_awaited_settles_it_and_keeps_its_category() {
        for (number, group, amount, day) in [
            (1, EntryGroup::Income, 150_000, date!(2026 - 12 - 21)),
            (2, EntryGroup::Expense, 20_000, date!(2026 - 12 - 22)),
        ] {
            let scene = Scene::new();
            let before = typed(&scene, group, amount);
            let before = scene.store(&scene.company, before).await;
            let id = scene.upload(OFX).await.unwrap().statement.id;
            let with_category = ChosenLine {
                category_id: Some(scene.company.category(group)),
                ..scene.settling(number, before.id())
            };
            let refused = scene.confirm(id, vec![with_category]).await;
            assert_eq!(field(refused).as_deref(), Some("lines[0].category"));

            let expected = ConfirmedStatement {
                entries: 0,
                settled: 1,
                newest_on: day,
                other_amounts: vec![],
            };
            for _ in 0..2 {
                let lines = vec![scene.settling(number, before.id())];
                assert_eq!(scene.confirm(id, lines).await.unwrap(), expected);
            }
            let settled = EntryData {
                date: day,
                status: EntryStatus::Settled,
                account_id: Some(scene.company.account),
                ..before.data().clone()
            };
            let entries = scene.entries.entries();
            assert_eq!(entries.len(), 1);
            assert!(*entries[0].data() == settled);
        }
    }

    #[tokio::test]
    async fn what_has_a_record_of_its_own_is_never_settled_by_a_line() {
        let changes: [fn(&mut EntryData); 4] = [
            |data| data.transfer_id = Some(Uuid::now_v7()),
            |data| data.origin = EntryOrigin::Charge(Uuid::now_v7()),
            |data| data.origin = EntryOrigin::Loan(Uuid::now_v7()),
            |data| data.status = EntryStatus::Settled,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let scene = Scene::new();
            let mut data = typed(&scene, EntryGroup::Expense, 20_000);
            change(&mut data);
            let before = scene.store(&scene.company, data).await;
            let preview = scene.upload(OFX).await.unwrap();
            assert_eq!(preview.checked[1].similar, Some(before.id()));
            let lines = vec![scene.settling(2, before.id())];
            let refused = scene.confirm(preview.statement.id, lines).await;
            assert!(
                matches!(refused, Err(UseCaseError::Refused(_))),
                "case {index}"
            );
            assert_eq!(scene.entries.entries(), [before]);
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
            status: EntryStatus::Settled,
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

    fn of_another_amount(scene: &Scene) -> EntryData {
        EntryData {
            amount: cents(160_000),
            ..awaited(scene)
        }
    }

    #[tokio::test]
    async fn a_line_with_another_amount_settles_the_commission_the_person_chose() {
        let scene = Scene::new();
        let before = scene.store(&scene.company, of_another_amount(&scene)).await;
        let next = scene.store(&scene.company, of_another_amount(&scene)).await;
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let lines = || {
            vec![
                scene.settling_other(1, before.id(), 160_000),
                scene.line(2, EntryGroup::Expense),
            ]
        };
        let expected = ConfirmedStatement {
            entries: 1,
            settled: 1,
            newest_on: date!(2026 - 12 - 22),
            other_amounts: vec![OtherAmount {
                entry_id: before.id(),
                description: before.data().description.clone(),
                expected: 160_000,
                amount: 150_000,
            }],
        };
        for _ in 0..2 {
            assert_eq!(scene.confirm(id, lines()).await.unwrap(), expected);
        }
        let entries = scene.entries.entries();
        assert_eq!(entries.len(), 3);
        let find = |id: Uuid| entries.iter().find(|entry| entry.id() == id).unwrap();
        let settled = EntryData {
            date: date!(2026 - 12 - 21),
            amount: cents(150_000),
            status: EntryStatus::Settled,
            account_id: Some(scene.company.account),
            ..before.data().clone()
        };
        assert!(*find(before.id()).data() == settled);
        assert!(*find(next.id()) == next, "the other installment changed");
        let events = scene.entries.events();
        let both = serde_json::json!([160_000, 150_000]);
        assert!(
            events
                .iter()
                .any(|event| event.payload["changes"]["amount_cents"] == both)
        );

        let again = scene.upload(OFX).await.unwrap();
        assert_eq!(again.checked[0].situation, LineSituation::AlreadyImported);
    }

    #[tokio::test]
    async fn the_same_amount_is_settled_too_and_has_no_difference_to_tell() {
        let scene = Scene::new();
        // Too far for the system to suggest it.
        let far = EntryData {
            date: date!(2026 - 06 - 10),
            ..awaited(&scene)
        };
        let far = scene.store(&scene.company, far).await.id();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let lines = vec![scene.settling_other(1, far, 150_000)];
        let confirmed = scene.confirm(id, lines).await.unwrap();
        assert_eq!((confirmed.entries, confirmed.settled), (0, 1));
        assert!(confirmed.other_amounts.is_empty());
    }

    #[tokio::test]
    async fn only_an_installment_as_the_person_saw_it_takes_another_amount() {
        let scene = Scene::new();
        let base = of_another_amount(&scene);
        let ours = scene.store(&scene.company, base.clone()).await.id();
        let mut refused = vec![(ours, 159_999), (Uuid::now_v7(), 160_000)];
        let personal = EntryData {
            category_id: scene.personal.category(EntryGroup::Income),
            ..base.clone()
        };
        refused.push((scene.store(&scene.personal, personal).await.id(), 160_000));
        for data in [
            EntryData {
                transfer_id: Some(Uuid::now_v7()),
                ..base.clone()
            },
            EntryData {
                status: EntryStatus::Settled,
                ..base.clone()
            },
            EntryData {
                status: EntryStatus::Cancelled,
                ..base.clone()
            },
            EntryData {
                origin: EntryOrigin::Manual,
                ..base.clone()
            },
            EntryData {
                category_id: scene.company.category(EntryGroup::Expense),
                ..base
            },
        ] {
            refused.push((scene.store(&scene.company, data).await.id(), 160_000));
        }
        let before = scene.entries.entries();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        for (index, (sent, expected)) in refused.into_iter().enumerate() {
            let lines = vec![scene.settling_other(1, sent, expected)];
            let refused = scene.confirm(id, lines).await;
            assert!(
                matches!(refused, Err(UseCaseError::CommissionChanged)),
                "case {index}"
            );
        }
        assert!(scene.entries.entries() == before);
        let lines = vec![scene.settling_other(1, ours, 160_000)];
        assert_eq!(scene.confirm(id, lines).await.unwrap().settled, 1);
    }

    #[tokio::test]
    async fn one_installment_takes_one_line_however_it_was_chosen() {
        let scene = Scene::new();
        let suggested = scene.store(&scene.company, awaited(&scene)).await.id();
        let other = scene
            .store(&scene.company, of_another_amount(&scene))
            .await
            .id();
        let before = scene.entries.entries();
        let file = OFX.replace("-200.00", "1400.00");
        let id = scene.upload(&file).await.unwrap().statement.id;
        for (lines, expected) in [
            (
                vec![
                    scene.settling(1, suggested),
                    scene.settling_other(2, suggested, 150_000),
                ],
                "lines[1].settles_with_other_amount",
            ),
            (
                vec![
                    scene.settling_other(2, suggested, 150_000),
                    scene.settling(1, suggested),
                ],
                "lines[0].settles_with_other_amount",
            ),
            (
                vec![
                    ChosenLine {
                        situation: LineSituation::Similar,
                        ..scene.settling_other(1, other, 160_000)
                    },
                    scene.settling_other(2, other, 160_000),
                ],
                "lines[1].settles_with_other_amount",
            ),
        ] {
            let refused = scene.confirm(id, lines).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
        assert!(scene.entries.entries() == before);
    }

    #[tokio::test]
    async fn what_a_line_with_another_amount_cannot_be_is_said_on_its_field() {
        let scene = Scene::new();
        // Money that came in: of an outgoing line, only that is said.
        let file = OFX.replace("-35,90", "35,90");
        let id = scene.upload(&file).await.unwrap().statement.id;
        scene
            .confirm(id, vec![scene.line(3, EntryGroup::Income)])
            .await
            .unwrap();
        let other = scene
            .store(&scene.company, of_another_amount(&scene))
            .await
            .id();
        let before = scene.entries.entries();
        let id = scene.upload(&file).await.unwrap().statement.id;
        for (line, expected) in [
            (
                scene.settling_other(2, other, 160_000),
                "lines[0].settles_with_other_amount",
            ),
            (
                ChosenLine {
                    settles: Some(other),
                    ..scene.settling_other(1, other, 160_000)
                },
                "lines[0].settles_with_other_amount",
            ),
            (
                ChosenLine {
                    category_id: Some(scene.company.category(EntryGroup::Income)),
                    ..scene.settling_other(1, other, 160_000)
                },
                "lines[0].category",
            ),
            (
                ChosenLine {
                    situation: LineSituation::AlreadyImported,
                    ..scene.settling_other(3, other, 160_000)
                },
                "lines[0].situation",
            ),
        ] {
            let refused = scene.confirm(id, vec![line]).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
        assert!(scene.entries.entries() == before);
    }
}
