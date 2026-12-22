use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::FinanceMember;
use crate::application::usecases::book::list::ListedBook;
use crate::enterprise::value_objects::StartingCategory;
use crate::infra::http::dto::{BookKindDto, EntryGroupDto, RiskDto};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListBooksQuery {
    pub member_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListStartingCategoriesQuery {
    #[param(inline)]
    pub kind: BookKindDto,
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterBookBody {
    pub action_id: Uuid,
    pub name: String,
    pub kind: BookKindDto,
    #[serde(default)]
    pub left_out_categories: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateBookBody {
    pub version: i32,
    pub name: String,
    pub member_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct BookDto {
    pub id: Uuid,
    pub name: String,
    pub kind: BookKindDto,
    pub version: i32,
    pub member_ids: Option<Vec<Uuid>>,
}

impl From<ListedBook> for BookDto {
    fn from(listed: ListedBook) -> Self {
        Self {
            id: listed.book.id(),
            name: listed.book.name().into(),
            kind: listed.book.kind().into(),
            version: listed.book.version(),
            member_ids: listed.member_ids,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BookResponse {
    pub data: BookDto,
}

impl From<ListedBook> for BookResponse {
    fn from(listed: ListedBook) -> Self {
        Self {
            data: listed.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BookListResponse {
    pub data: Vec<BookDto>,
}

#[derive(Serialize, ToSchema)]
pub struct FinanceMemberDto {
    pub id: Uuid,
    pub name: String,
}

impl From<FinanceMember> for FinanceMemberDto {
    fn from(member: FinanceMember) -> Self {
        Self {
            id: member.id,
            name: member.name,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FinanceMemberListResponse {
    pub data: Vec<FinanceMemberDto>,
}

#[derive(Serialize, ToSchema)]
pub struct StartingCategoryDto {
    pub name: &'static str,
    pub group: EntryGroupDto,
    pub risk: Option<RiskDto>,
    pub subcategory: Option<&'static str>,
}

impl From<StartingCategory> for StartingCategoryDto {
    fn from(category: StartingCategory) -> Self {
        Self {
            name: category.name,
            group: category.group.into(),
            risk: category.risk.map(Into::into),
            subcategory: category.subcategory,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct StartingCategoryListResponse {
    pub data: Vec<StartingCategoryDto>,
}
