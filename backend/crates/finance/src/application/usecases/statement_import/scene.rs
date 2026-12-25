use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use time::macros::datetime;
use uuid::Uuid;

use super::confirm::{
    ChosenLine, ConfirmStatementImportRequest, ConfirmStatementImportUseCase, ConfirmedStatement,
    SeenInstallment,
};
use super::register::{
    RegisterStatementImportRequest, RegisterStatementImportUseCase, RegisteredStatement,
};
use super::{StatementImportDesk, StatementPreview};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryEntryRepository, InMemoryStatementImportRepository,
};
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Book, CsvColumns, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, LineSituation};
use crate::test_support::{Catalog, actor, member, owner};

pub const NOW: OffsetDateTime = datetime!(2026-12-23 12:00 UTC);

pub const OFX: &str = "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nCHARSET:1252\n\n\
<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>BRL\n\
<BANKACCTFROM><BANKID>000<ACCTID>0042</BANKACCTFROM><BANKTRANLIST>\n\
<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261221120000[-3:BRT]<TRNAMT>1500.00<FITID>A1<MEMO>Pix recebido</STMTTRN>\n\
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261222<TRNAMT>-200.00<FITID>A2<MEMO>Material</STMTTRN>\n\
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261222<TRNAMT>-35,90<FITID>A3<MEMO>Tarifa</STMTTRN>\n\
</BANKTRANLIST></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>\n";

pub struct Scene {
    pub desk: StatementImportDesk,
    pub entries: Arc<InMemoryEntryRepository>,
    pub statements: Arc<InMemoryStatementImportRepository>,
    pub company: Catalog,
    pub personal: Catalog,
    pub owner: Actor,
    pub company_member: Actor,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let [company, personal] = [
            ("Empresa", BookKind::Business),
            ("Pessoal", BookKind::Personal),
        ]
        .map(|(name, kind)| {
            let book = Book::new(workspace_id, name, kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let company_member = actor(workspace_id, &[ACCESS_PERMISSION]);
        let person = member(company_member.user_id());
        books.grant(company.book.book_id, person.id);
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![person]);
        let entries = Arc::new(InMemoryEntryRepository::with([
            company.book.clone(),
            personal.book.clone(),
        ]));
        let statements = Arc::new(InMemoryStatementImportRepository::new(entries.clone()));
        Self {
            desk: StatementImportDesk::new(
                BookAccess::new(books, members),
                entries.clone(),
                entries.clone(),
                statements.clone(),
            ),
            entries,
            statements,
            company,
            personal,
            owner,
            company_member,
        }
    }

    pub fn request(
        &self,
        bytes: &[u8],
        columns: Option<CsvColumns>,
    ) -> RegisterStatementImportRequest {
        RegisterStatementImportRequest {
            book_id: self.company.book.book_id,
            account_id: self.company.account,
            columns,
            bytes: bytes.into(),
            now: NOW,
        }
    }

    pub async fn send(
        &self,
        bytes: &[u8],
        columns: Option<CsvColumns>,
    ) -> Result<RegisteredStatement, UseCaseError> {
        RegisterStatementImportUseCase::new(self.desk.clone())
            .handle(&self.owner, self.request(bytes, columns))
            .await
            .map(|response| response.data)
    }

    pub async fn upload_as(
        &self,
        person: &Actor,
        text: &str,
    ) -> Result<StatementPreview, UseCaseError> {
        let response = RegisterStatementImportUseCase::new(self.desk.clone())
            .handle(person, self.request(text.as_bytes(), None))
            .await?;
        match response.data {
            RegisteredStatement::Preview(preview) => Ok(*preview),
            RegisteredStatement::ColumnsToChoose(_) => panic!("not an OFX file"),
        }
    }

    pub async fn upload(&self, text: &str) -> Result<StatementPreview, UseCaseError> {
        self.upload_as(&self.owner, text).await
    }

    pub async fn confirm(
        &self,
        id: Uuid,
        lines: Vec<ChosenLine>,
    ) -> Result<ConfirmedStatement, UseCaseError> {
        let request = ConfirmStatementImportRequest {
            book_id: self.company.book.book_id,
            id,
            lines,
            now: NOW,
        };
        ConfirmStatementImportUseCase::new(self.desk.clone())
            .handle(&self.owner, request)
            .await
            .map(|response| response.data)
    }

    pub fn line(&self, number: usize, group: EntryGroup) -> ChosenLine {
        ChosenLine {
            number,
            situation: LineSituation::New,
            category_id: Some(self.company.category(group)),
            settles: None,
            settles_other: None,
        }
    }

    pub fn settling(&self, number: usize, id: Uuid) -> ChosenLine {
        ChosenLine {
            number,
            situation: LineSituation::Similar,
            category_id: None,
            settles: Some(id),
            settles_other: None,
        }
    }

    pub fn settling_other(&self, number: usize, id: Uuid, expected: i64) -> ChosenLine {
        ChosenLine {
            number,
            situation: LineSituation::New,
            category_id: None,
            settles: None,
            settles_other: Some(SeenInstallment {
                entry_id: id,
                expected,
            }),
        }
    }

    pub async fn store(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.owner).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}
