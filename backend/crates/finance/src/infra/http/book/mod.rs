mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    BookListResponse, BookResponse, FinanceMemberListResponse, ListBooksQuery,
    ListStartingCategoriesQuery, RegisterBookBody, StartingCategoryListResponse, UpdateBookBody,
};
use crate::application::usecases::book::list::{ListBooksRequest, ListBooksUseCase, ListedBook};
use crate::application::usecases::book::list_members::{
    ListFinanceMembersRequest, ListFinanceMembersUseCase,
};
use crate::application::usecases::book::list_starting_categories::{
    ListStartingCategoriesRequest, ListStartingCategoriesUseCase,
};
use crate::application::usecases::book::register::{RegisterBookRequest, RegisterBookUseCase};
use crate::application::usecases::book::remove::{RemoveBookRequest, RemoveBookUseCase};
use crate::application::usecases::book::update::{UpdateBookRequest, UpdateBookUseCase};
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(
    list_books,
    register_book,
    update_book,
    remove_book,
    list_members,
    list_starting_categories
))]
pub struct ApiDoc;

#[derive(Clone)]
struct BookState {
    list: Arc<ListBooksUseCase>,
    list_members: Arc<ListFinanceMembersUseCase>,
    register: Arc<RegisterBookUseCase>,
    remove: Arc<RemoveBookUseCase>,
    update: Arc<UpdateBookUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let access = context.book_access();
    let books = context.book_repository();
    let members = context.members.clone();
    let state = BookState {
        list: Arc::new(ListBooksUseCase::new(
            access.clone(),
            books.clone(),
            members.clone(),
        )),
        list_members: Arc::new(ListFinanceMembersUseCase::new(members.clone())),
        register: Arc::new(RegisterBookUseCase::new(access.clone(), books.clone())),
        remove: Arc::new(RemoveBookUseCase::new(access.clone(), books.clone())),
        update: Arc::new(UpdateBookUseCase::new(access, books, members)),
    };
    Router::new()
        .route("/finance/books", get(list_books).post(register_book))
        .route(
            "/finance/books/{book_id}",
            put(update_book).delete(remove_book),
        )
        .route("/finance/members", get(list_members))
        .route(
            "/finance/starting-categories",
            get(list_starting_categories),
        )
        .with_state(state)
}

fn book_id(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("book"))
}

#[utoipa::path(
    get,
    path = "/finance/books",
    tag = "finance_book",
    operation_id = "listFinanceBooks",
    params(ListBooksQuery),
    responses(
        (status = 200, description = "The books this person opens, by name; never paginated. member_ids says who else opens each one now and is null for who is not the owner. With member_id (owner only), the books that member opens as soon as the member has finance access, even without it now", body = BookListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or member_id from who is not the owner", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_books(
    State(state): State<BookState>,
    actor: Actor,
    query: Result<Query<ListBooksQuery>, QueryRejection>,
) -> Result<Json<BookListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListBooksRequest {
        member_id: query.member_id,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(BookListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/finance/books",
    tag = "finance_book",
    operation_id = "registerFinanceBook",
    request_body = RegisterBookBody,
    responses(
        (status = 201, description = "Created with the starting categories, except the names in left_out_categories, and open only to the owner. The client makes action_id; repeating it gives the same book", body = BookResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 404, description = "The book of this action_id was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_book(
    State(state): State<BookState>,
    actor: Actor,
    body: Result<Json<RegisterBookBody>, JsonRejection>,
) -> Result<(StatusCode, Json<BookResponse>), UseCaseError> {
    let Json(body) = body?;
    let request = RegisterBookRequest {
        action_id: body.action_id,
        name: body.name,
        kind: body.kind.into(),
        left_out_categories: body.left_out_categories,
    };
    let book = state.register.handle(&actor, request).await?.data;
    let listed = ListedBook {
        book,
        member_ids: Some(Vec::new()),
    };
    Ok((StatusCode::CREATED, Json(listed.into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}",
    tag = "finance_book",
    operation_id = "updateFinanceBook",
    params(("book_id" = Uuid, Path)),
    request_body = UpdateBookBody,
    responses(
        (status = 200, description = "Name and access saved together: member_ids is everyone who opens the book besides the owner, and whoever is not there loses it", body = BookResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 404, description = "No such book in this workspace", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "Invalid name, or a member without finance access (field member_ids)", body = ErrorBody),
    )
)]
async fn update_book(
    State(state): State<BookState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateBookBody>, JsonRejection>,
) -> Result<Json<BookResponse>, UseCaseError> {
    let id = book_id(path)?;
    let Json(body) = body?;
    let request = UpdateBookRequest {
        id,
        version: body.version,
        name: body.name,
        member_ids: body.member_ids,
    };
    Ok(Json(
        state.update.handle(&actor, request).await?.data.into(),
    ))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}",
    tag = "finance_book",
    operation_id = "removeFinanceBook",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = BookResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 404, description = "No such book in this workspace", body = ErrorBody),
        (status = 409, description = "It has records (refused)", body = ErrorBody),
    )
)]
async fn remove_book(
    State(state): State<BookState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<BookResponse>, UseCaseError> {
    let request = RemoveBookRequest { id: book_id(path)? };
    let book = state.remove.handle(&actor, request).await?.data;
    let listed = ListedBook {
        book,
        member_ids: Some(Vec::new()),
    };
    Ok(Json(listed.into()))
}

#[utoipa::path(
    get,
    path = "/finance/members",
    tag = "finance_book",
    operation_id = "listFinanceMembers",
    responses(
        (status = 200, description = "Who has finance access now, without the owner. Never paginated", body = FinanceMemberListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
    )
)]
async fn list_members(
    State(state): State<BookState>,
    actor: Actor,
) -> Result<Json<FinanceMemberListResponse>, UseCaseError> {
    let response = state
        .list_members
        .handle(&actor, ListFinanceMembersRequest)
        .await?;
    Ok(Json(FinanceMemberListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/starting-categories",
    tag = "finance_book",
    operation_id = "listFinanceStartingCategories",
    params(ListStartingCategoriesQuery),
    responses(
        (status = 200, description = "What a new book of this kind starts with; a subcategory is created with its category", body = StartingCategoryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 422, description = "Invalid kind", body = ErrorBody),
    )
)]
async fn list_starting_categories(
    actor: Actor,
    query: Result<Query<ListStartingCategoriesQuery>, QueryRejection>,
) -> Result<Json<StartingCategoryListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListStartingCategoriesRequest {
        kind: query.kind.into(),
    };
    let response = ListStartingCategoriesUseCase.handle(&actor, request)?;
    Ok(Json(StartingCategoryListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}
