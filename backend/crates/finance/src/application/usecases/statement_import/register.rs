use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{StatementImportDesk, StatementPreview};
use crate::application::calculation::away_from_requests;
use crate::enterprise::entities::{
    CsvColumns, CsvTable, NewStatement, StatementFile, StatementImport, StatementLine,
};
use crate::enterprise::value_objects::StatementFormat;

pub struct RegisterStatementImportRequest {
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub columns: Option<CsvColumns>,
    pub bytes: Vec<u8>,
    pub now: OffsetDateTime,
}

pub enum RegisteredStatement {
    Preview(Box<StatementPreview>),
    ColumnsToChoose(CsvTable),
}

pub struct RegisterStatementImportResponse {
    pub data: RegisteredStatement,
}

pub struct RegisterStatementImportUseCase {
    desk: StatementImportDesk,
}

impl RegisterStatementImportUseCase {
    pub fn new(desk: StatementImportDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterStatementImportRequest,
    ) -> Result<RegisterStatementImportResponse, UseCaseError> {
        actor.require_change()?;
        let (workspace_id, user_id) = (actor.workspace_id(), actor.user_id());
        self.desk.book_access.open(actor, request.book_id).await?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(workspace_id, request.book_id)
            .await?;
        catalog
            .account(request.account_id)
            .filter(|account| !account.is_removed())
            .ok_or_else(|| UseCaseError::validation("account", "Escolha uma opção deste livro."))?;
        let repository = &self.desk.statement_import_repository;
        if let Some(until) = repository
            .full_until(workspace_id, user_id, request.now)
            .await?
        {
            return Err(UseCaseError::DailyLimitReached {
                retry_after: until - request.now,
            });
        }
        let (bytes, columns) = (request.bytes, request.columns);
        let content = away_from_requests(move || read_content(&bytes, columns)).await??;
        let (format, lines) = match content {
            Content::Lines(format, lines) => (format, lines),
            Content::ColumnsToChoose(table) => {
                return Ok(RegisterStatementImportResponse {
                    data: RegisteredStatement::ColumnsToChoose(table),
                });
            }
        };
        let statement = NewStatement {
            workspace_id,
            book_id: request.book_id,
            account_id: request.account_id,
            user_id,
            format,
            lines,
        };
        let statement = StatementImport::new(statement, request.now)?;
        repository.create(&statement, request.now).await?;
        let preview = self.desk.preview(actor, statement).await?;
        Ok(RegisterStatementImportResponse {
            data: RegisteredStatement::Preview(Box::new(preview)),
        })
    }
}

enum Content {
    Lines(StatementFormat, Vec<StatementLine>),
    ColumnsToChoose(CsvTable),
}

fn read_content(bytes: &[u8], columns: Option<CsvColumns>) -> Result<Content, UseCaseError> {
    Ok(match (StatementFile::read(bytes)?, columns) {
        (StatementFile::Ofx(lines), _) => Content::Lines(StatementFormat::Ofx, lines),
        (StatementFile::Csv(table), Some(columns)) => {
            Content::Lines(StatementFormat::Csv, table.lines(&columns)?)
        }
        (StatementFile::Csv(table), None) => Content::ColumnsToChoose(table),
    })
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::repositories::traits::OPEN_PREVIEWS_MAX;
    use crate::application::usecases::statement_import::scene::{NOW, OFX, Scene, field, status};
    use crate::enterprise::entities::AmountColumns;
    use crate::enterprise::value_objects::LineSituation;
    use crate::test_support::owner;

    const CSV: &str = "Data;Histórico;Valor\n22/12/2026;Pix;1.500,00\n23/12/2026;Taxa;1.234\n";

    #[tokio::test]
    async fn a_preview_writes_no_entry_and_keeps_each_line_with_its_state() {
        let scene = Scene::new();
        let preview = scene.upload(OFX).await.unwrap();
        assert_eq!(preview.statement.lines.len(), 3);
        assert_eq!(preview.account, "Conta");
        assert_eq!(preview.statement.format, StatementFormat::Ofx);
        assert_eq!(preview.statement.expires_at, NOW + Duration::hours(24));
        assert!(
            preview
                .checked
                .iter()
                .all(|line| line.situation == LineSituation::New)
        );
        assert!(scene.entries.entries().is_empty());
        assert!(scene.entries.events().is_empty() && scene.statements.events().is_empty());
    }

    #[tokio::test]
    async fn a_csv_file_asks_for_its_columns_before_anything_is_kept() {
        let scene = Scene::new();
        let asked = scene.send(CSV.as_bytes(), None).await.unwrap();
        let RegisteredStatement::ColumnsToChoose(table) = asked else {
            panic!("a preview without columns");
        };
        assert_eq!(table.sample().len(), 3);
        assert!(scene.statements.statements().is_empty());

        let columns = CsvColumns {
            has_header: true,
            date: 0,
            description: 1,
            amount: AmountColumns::Signed(2),
        };
        let sent = scene.send(CSV.as_bytes(), Some(columns)).await.unwrap();
        let RegisteredStatement::Preview(preview) = sent else {
            panic!("columns asked twice");
        };
        let situations: Vec<_> = preview.checked.iter().map(|line| line.situation).collect();
        assert_eq!(situations, [LineSituation::New, LineSituation::Error]);
        assert_eq!(preview.statement.format, StatementFormat::Csv);
    }

    #[tokio::test]
    async fn the_account_is_of_the_book_and_the_book_is_one_the_person_opens() {
        let scene = Scene::new();
        let request = |book_id, account_id| RegisterStatementImportRequest {
            book_id,
            account_id,
            columns: None,
            bytes: OFX.into(),
            now: NOW,
        };
        let use_case = RegisterStatementImportUseCase::new(scene.desk.clone());
        let (company, personal) = (&scene.company, &scene.personal);
        let foreign = request(company.book.book_id, personal.account);
        let refused = use_case.handle(&scene.owner, foreign).await;
        assert_eq!(field(refused).as_deref(), Some("account"));
        for person in [&scene.company_member, &owner(Uuid::now_v7())] {
            let closed = request(personal.book.book_id, personal.account);
            assert_eq!(status(use_case.handle(person, closed).await), 404);
        }
        assert!(scene.statements.statements().is_empty());
    }

    #[tokio::test]
    async fn a_person_keeps_a_limited_number_of_previews_open() {
        let scene = Scene::new();
        for _ in 0..OPEN_PREVIEWS_MAX {
            scene.upload(OFX).await.unwrap();
        }
        let refused = scene.upload(OFX).await;
        let Err(UseCaseError::DailyLimitReached { retry_after }) = refused else {
            panic!("no limit");
        };
        assert_eq!(retry_after, Duration::hours(24));
        let request = RegisterStatementImportRequest {
            now: NOW + Duration::hours(24),
            ..scene.request(OFX.as_bytes(), None)
        };
        let use_case = RegisterStatementImportUseCase::new(scene.desk.clone());
        assert_eq!(status(use_case.handle(&scene.owner, request).await), 200);
    }
}
