mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AccountResponse, CardResponse, CatalogResponse, CategoryResponse, RegisterAccountBody,
    RegisterCardBody, RegisterCategoryBody, RegisterSubcategoryBody, SubcategoryResponse,
    UpdateAccountBody, UpdateCardBody, UpdateCategoryBody, UpdateSubcategoryBody,
};
use crate::application::catalog_data::CatalogData;
use crate::application::usecases::catalog::get::{GetCatalogRequest, GetCatalogUseCase};
use crate::application::usecases::catalog::register::{
    RegisterRecordRequest, RegisterRecordUseCase,
};
use crate::application::usecases::catalog::remove::{RemoveRecordRequest, RemoveRecordUseCase};
use crate::application::usecases::catalog::update::{UpdateRecordRequest, UpdateRecordUseCase};
use crate::context::FinanceContext;
use crate::enterprise::entities::{
    AccountData, BookRecord, CardData, CategoryData, SubcategoryData,
};
use crate::infra::database::PostgresCatalogRepository;
use crate::infra::database::StoredRecord;

#[derive(OpenApi)]
#[openapi(paths(
    get_catalog,
    register_category,
    update_category,
    remove_category,
    register_subcategory,
    update_subcategory,
    remove_subcategory,
    register_account,
    update_account,
    remove_account,
    register_card,
    update_card,
    remove_card
))]
pub struct ApiDoc;

struct RecordState<D> {
    register: Arc<RegisterRecordUseCase<D>>,
    update: Arc<UpdateRecordUseCase<D>>,
    remove: Arc<RemoveRecordUseCase<D>>,
}

impl<D> Clone for RecordState<D> {
    fn clone(&self) -> Self {
        Self {
            register: self.register.clone(),
            update: self.update.clone(),
            remove: self.remove.clone(),
        }
    }
}

impl<D: StoredRecord> RecordState<D> {
    fn new(context: &FinanceContext) -> Self {
        let access = context.book_access();
        let entries = context.entry_repository();
        let records = Arc::new(PostgresCatalogRepository::new(context.pool.clone()));
        Self {
            register: Arc::new(RegisterRecordUseCase::new(
                access.clone(),
                entries.clone(),
                records.clone(),
            )),
            update: Arc::new(UpdateRecordUseCase::new(
                access.clone(),
                entries.clone(),
                records.clone(),
            )),
            remove: Arc::new(RemoveRecordUseCase::new(access, entries, records)),
        }
    }
}

impl<D: CatalogData> RecordState<D> {
    async fn register(
        &self,
        actor: &Actor,
        book_id: Uuid,
        data: D,
    ) -> Result<BookRecord<D>, UseCaseError> {
        let request = RegisterRecordRequest { book_id, data };
        Ok(self.register.handle(actor, request).await?.data)
    }

    async fn update(
        &self,
        actor: &Actor,
        (book_id, id): (Uuid, Uuid),
        version: i32,
        data: D,
    ) -> Result<BookRecord<D>, UseCaseError> {
        let request = UpdateRecordRequest {
            book_id,
            id,
            version,
            today: clock::business_date(clock::now()),
            data,
        };
        Ok(self.update.handle(actor, request).await?.data)
    }

    async fn remove(
        &self,
        actor: &Actor,
        (book_id, id): (Uuid, Uuid),
    ) -> Result<BookRecord<D>, UseCaseError> {
        let request = RemoveRecordRequest { book_id, id };
        Ok(self.remove.handle(actor, request).await?.data)
    }
}

pub fn router(context: &FinanceContext) -> Router {
    let get_catalog_use_case = Arc::new(GetCatalogUseCase::new(
        context.book_access(),
        context.book_repository(),
        context.entry_repository(),
    ));
    let categories = Router::new()
        .route(
            "/finance/books/{book_id}/categories",
            post(register_category),
        )
        .route(
            "/finance/books/{book_id}/categories/{id}",
            put(update_category).delete(remove_category),
        )
        .with_state(RecordState::<CategoryData>::new(context));
    let subcategories = Router::new()
        .route(
            "/finance/books/{book_id}/subcategories",
            post(register_subcategory),
        )
        .route(
            "/finance/books/{book_id}/subcategories/{id}",
            put(update_subcategory).delete(remove_subcategory),
        )
        .with_state(RecordState::<SubcategoryData>::new(context));
    let accounts = Router::new()
        .route("/finance/books/{book_id}/accounts", post(register_account))
        .route(
            "/finance/books/{book_id}/accounts/{id}",
            put(update_account).delete(remove_account),
        )
        .with_state(RecordState::<AccountData>::new(context));
    let cards = Router::new()
        .route("/finance/books/{book_id}/cards", post(register_card))
        .route(
            "/finance/books/{book_id}/cards/{id}",
            put(update_card).delete(remove_card),
        )
        .with_state(RecordState::<CardData>::new(context));
    Router::new()
        .route("/finance/books/{book_id}/catalog", get(get_catalog))
        .with_state(get_catalog_use_case)
        .merge(categories)
        .merge(subcategories)
        .merge(accounts)
        .merge(cards)
}

fn book_id(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("book"))
}

fn record_ids(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(Uuid, Uuid), UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("record"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/catalog",
    tag = "finance_catalog",
    operation_id = "getFinanceCatalog",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "What the book offers now, by name; what was removed is out. Never paginated. limit is in cents. A subcategory without category is of all of them. ids_with_entries has what an entry uses or used, a removed entry included", body = CatalogResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
    )
)]
async fn get_catalog(
    State(use_case): State<Arc<GetCatalogUseCase>>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CatalogResponse>, UseCaseError> {
    let request = GetCatalogRequest {
        book_id: book_id(path)?,
    };
    Ok(Json(use_case.handle(&actor, request).await?.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/categories",
    tag = "finance_catalog",
    operation_id = "registerFinanceCategory",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterCategoryBody,
    responses(
        (status = 201, description = "Registered", body = CategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn register_category(
    State(state): State<RecordState<CategoryData>>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterCategoryBody>, JsonRejection>,
) -> Result<(StatusCode, Json<CategoryResponse>), UseCaseError> {
    let book_id = book_id(path)?;
    let Json(body) = body?;
    let record = state.register(&actor, book_id, body.into()).await?;
    Ok((StatusCode::CREATED, Json((&record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/categories/{id}",
    tag = "finance_catalog",
    operation_id = "updateFinanceCategory",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateCategoryBody,
    responses(
        (status = 200, description = "Saved; an optional field left out is erased", body = CategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version, or it has entries and the group or risk changed (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn update_category(
    State(state): State<RecordState<CategoryData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateCategoryBody>, JsonRejection>,
) -> Result<Json<CategoryResponse>, UseCaseError> {
    let ids = record_ids(path)?;
    let Json(body) = body?;
    let version = body.version;
    let record = state.update(&actor, ids, version, body.into()).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/categories/{id}",
    tag = "finance_catalog",
    operation_id = "removeFinanceCategory",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed; old entries keep it", body = CategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "It changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_category(
    State(state): State<RecordState<CategoryData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<CategoryResponse>, UseCaseError> {
    let record = state.remove(&actor, record_ids(path)?).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/subcategories",
    tag = "finance_catalog",
    operation_id = "registerFinanceSubcategory",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterSubcategoryBody,
    responses(
        (status = 201, description = "Registered", body = SubcategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book or the category was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, a repeated name (field name) or a category of another book (field category)", body = ErrorBody),
    )
)]
async fn register_subcategory(
    State(state): State<RecordState<SubcategoryData>>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterSubcategoryBody>, JsonRejection>,
) -> Result<(StatusCode, Json<SubcategoryResponse>), UseCaseError> {
    let book_id = book_id(path)?;
    let Json(body) = body?;
    let record = state.register(&actor, book_id, body.into()).await?;
    Ok((StatusCode::CREATED, Json((&record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/subcategories/{id}",
    tag = "finance_catalog",
    operation_id = "updateFinanceSubcategory",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateSubcategoryBody,
    responses(
        (status = 200, description = "Saved; an optional field left out is erased", body = SubcategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version, or it has entries and the category changed (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field, a repeated name (field name) or a category of another book (field category)", body = ErrorBody),
    )
)]
async fn update_subcategory(
    State(state): State<RecordState<SubcategoryData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateSubcategoryBody>, JsonRejection>,
) -> Result<Json<SubcategoryResponse>, UseCaseError> {
    let ids = record_ids(path)?;
    let Json(body) = body?;
    let version = body.version;
    let record = state.update(&actor, ids, version, body.into()).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/subcategories/{id}",
    tag = "finance_catalog",
    operation_id = "removeFinanceSubcategory",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed; old entries keep it", body = SubcategoryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "It changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_subcategory(
    State(state): State<RecordState<SubcategoryData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<SubcategoryResponse>, UseCaseError> {
    let record = state.remove(&actor, record_ids(path)?).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/accounts",
    tag = "finance_catalog",
    operation_id = "registerFinanceAccount",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterAccountBody,
    responses(
        (status = 201, description = "Registered", body = AccountResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn register_account(
    State(state): State<RecordState<AccountData>>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterAccountBody>, JsonRejection>,
) -> Result<(StatusCode, Json<AccountResponse>), UseCaseError> {
    let book_id = book_id(path)?;
    let Json(body) = body?;
    let record = state.register(&actor, book_id, body.try_into()?).await?;
    Ok((StatusCode::CREATED, Json((&record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/accounts/{id}",
    tag = "finance_catalog",
    operation_id = "updateFinanceAccount",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateAccountBody,
    responses(
        (status = 200, description = "Saved; an optional field left out is erased", body = AccountResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn update_account(
    State(state): State<RecordState<AccountData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateAccountBody>, JsonRejection>,
) -> Result<Json<AccountResponse>, UseCaseError> {
    let ids = record_ids(path)?;
    let Json(body) = body?;
    let version = body.version;
    let record = state.update(&actor, ids, version, body.try_into()?).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/accounts/{id}",
    tag = "finance_catalog",
    operation_id = "removeFinanceAccount",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed; old entries keep it", body = AccountResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "It changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_account(
    State(state): State<RecordState<AccountData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<AccountResponse>, UseCaseError> {
    let record = state.remove(&actor, record_ids(path)?).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/cards",
    tag = "finance_catalog",
    operation_id = "registerFinanceCard",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterCardBody,
    responses(
        (status = 201, description = "Registered", body = CardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn register_card(
    State(state): State<RecordState<CardData>>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterCardBody>, JsonRejection>,
) -> Result<(StatusCode, Json<CardResponse>), UseCaseError> {
    let book_id = book_id(path)?;
    let Json(body) = body?;
    let record = state.register(&actor, book_id, body.try_into()?).await?;
    Ok((StatusCode::CREATED, Json((&record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/cards/{id}",
    tag = "finance_catalog",
    operation_id = "updateFinanceCard",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateCardBody,
    responses(
        (status = 200, description = "Saved; an optional field left out is erased", body = CardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "Invalid field, or a repeated name (field name)", body = ErrorBody),
    )
)]
async fn update_card(
    State(state): State<RecordState<CardData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateCardBody>, JsonRejection>,
) -> Result<Json<CardResponse>, UseCaseError> {
    let ids = record_ids(path)?;
    let Json(body) = body?;
    let version = body.version;
    let record = state.update(&actor, ids, version, body.try_into()?).await?;
    Ok(Json((&record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/cards/{id}",
    tag = "finance_catalog",
    operation_id = "removeFinanceCard",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed; old entries keep it", body = CardResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "It has pending entries (refused)", body = ErrorBody),
    )
)]
async fn remove_card(
    State(state): State<RecordState<CardData>>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<CardResponse>, UseCaseError> {
    let record = state.remove(&actor, record_ids(path)?).await?;
    Ok(Json((&record).into()))
}
