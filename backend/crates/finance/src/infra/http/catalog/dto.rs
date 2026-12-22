use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::catalog::get::GetCatalogResponse;
use crate::enterprise::entities::{
    Account, AccountData, Card, CardData, Category, CategoryData, Subcategory, SubcategoryData,
};
use crate::enterprise::value_objects::{Amount, BillingDay, LastDigits};
use crate::infra::http::dto::{EntryGroupDto, RiskDto};

fn last_digits(value: Option<String>) -> Result<Option<LastDigits>, UseCaseError> {
    value
        .filter(|value| !value.trim().is_empty())
        .as_deref()
        .map(LastDigits::parse)
        .transpose()
}

macro_rules! record_bodies {
    ($register:ident, $update:ident { $($field:ident: $type:ty),+ $(,)? }) => {
        #[derive(Deserialize, ToSchema)]
        pub struct $register {
            $(pub $field: $type),+
        }

        #[derive(Deserialize, ToSchema)]
        pub struct $update {
            pub version: i32,
            $(pub $field: $type),+
        }
    };
}

macro_rules! record_response {
    ($response:ident, $dto:ident, $record:ident) => {
        #[derive(Serialize, ToSchema)]
        pub struct $response {
            pub data: $dto,
        }

        impl From<&$record> for $response {
            fn from(record: &$record) -> Self {
                Self {
                    data: record.into(),
                }
            }
        }
    };
}

record_bodies!(
    RegisterCategoryBody,
    UpdateCategoryBody {
        name: String,
        group: EntryGroupDto,
        risk: Option<RiskDto>,
        external_reference: Option<String>,
    }
);
record_bodies!(
    RegisterSubcategoryBody,
    UpdateSubcategoryBody {
        name: String,
        category: Option<Uuid>,
    }
);
record_bodies!(
    RegisterAccountBody,
    UpdateAccountBody {
        name: String,
        bank: Option<String>,
        last_digits: Option<String>,
    }
);
record_bodies!(
    RegisterCardBody,
    UpdateCardBody {
        name: String,
        limit: i64,
        closing_day: i64,
        due_day: i64,
        last_digits: Option<String>,
        external_reference: Option<String>,
    }
);

macro_rules! into_data {
    ($($category:ident, $subcategory:ident, $account:ident, $card:ident);+ $(;)?) => {
        $(
            impl From<$category> for CategoryData {
                fn from(body: $category) -> Self {
                    Self {
                        name: body.name,
                        group: body.group.into(),
                        risk: body.risk.map(Into::into),
                        external_reference: body.external_reference,
                    }
                }
            }

            impl From<$subcategory> for SubcategoryData {
                fn from(body: $subcategory) -> Self {
                    Self {
                        category_id: body.category,
                        name: body.name,
                    }
                }
            }

            impl TryFrom<$account> for AccountData {
                type Error = UseCaseError;

                fn try_from(body: $account) -> Result<Self, Self::Error> {
                    Ok(Self {
                        name: body.name,
                        bank: body.bank,
                        last_digits: last_digits(body.last_digits)?,
                    })
                }
            }

            impl TryFrom<$card> for CardData {
                type Error = UseCaseError;

                fn try_from(body: $card) -> Result<Self, Self::Error> {
                    Ok(Self {
                        name: body.name,
                        limit: Amount::new("limit", body.limit)?,
                        closing_day: BillingDay::new("closing_day", body.closing_day)?,
                        due_day: BillingDay::new("due_day", body.due_day)?,
                        last_digits: last_digits(body.last_digits)?,
                        external_reference: body.external_reference,
                    })
                }
            }
        )+
    };
}

into_data!(
    RegisterCategoryBody, RegisterSubcategoryBody, RegisterAccountBody, RegisterCardBody;
    UpdateCategoryBody, UpdateSubcategoryBody, UpdateAccountBody, UpdateCardBody;
);

#[derive(Serialize, ToSchema)]
pub struct CategoryDto {
    pub id: Uuid,
    pub name: String,
    pub group: EntryGroupDto,
    pub risk: Option<RiskDto>,
    pub external_reference: Option<String>,
    pub version: i32,
}

impl From<&Category> for CategoryDto {
    fn from(category: &Category) -> Self {
        let data = category.data();
        Self {
            id: category.id(),
            name: data.name.clone(),
            group: data.group.into(),
            risk: data.risk.map(Into::into),
            external_reference: data.external_reference.clone(),
            version: category.version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SubcategoryDto {
    pub id: Uuid,
    pub name: String,
    pub category: Option<Uuid>,
    pub version: i32,
}

impl From<&Subcategory> for SubcategoryDto {
    fn from(subcategory: &Subcategory) -> Self {
        Self {
            id: subcategory.id(),
            name: subcategory.data().name.clone(),
            category: subcategory.data().category_id,
            version: subcategory.version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AccountDto {
    pub id: Uuid,
    pub name: String,
    pub bank: Option<String>,
    pub last_digits: Option<String>,
    pub version: i32,
}

impl From<&Account> for AccountDto {
    fn from(account: &Account) -> Self {
        let data = account.data();
        Self {
            id: account.id(),
            name: data.name.clone(),
            bank: data.bank.clone(),
            last_digits: data
                .last_digits
                .as_ref()
                .map(|digits| digits.as_str().into()),
            version: account.version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CardDto {
    pub id: Uuid,
    pub name: String,
    pub limit: i64,
    pub closing_day: u8,
    pub due_day: u8,
    pub last_digits: Option<String>,
    pub external_reference: Option<String>,
    pub version: i32,
}

impl From<&Card> for CardDto {
    fn from(card: &Card) -> Self {
        let data = card.data();
        Self {
            id: card.id(),
            name: data.name.clone(),
            limit: data.limit.cents(),
            closing_day: data.closing_day.get(),
            due_day: data.due_day.get(),
            last_digits: data
                .last_digits
                .as_ref()
                .map(|digits| digits.as_str().into()),
            external_reference: data.external_reference.clone(),
            version: card.version(),
        }
    }
}

record_response!(CategoryResponse, CategoryDto, Category);
record_response!(SubcategoryResponse, SubcategoryDto, Subcategory);
record_response!(AccountResponse, AccountDto, Account);
record_response!(CardResponse, CardDto, Card);

#[derive(Serialize, ToSchema)]
pub struct CatalogDto {
    pub categories: Vec<CategoryDto>,
    pub subcategories: Vec<SubcategoryDto>,
    pub accounts: Vec<AccountDto>,
    pub cards: Vec<CardDto>,
    pub ids_with_entries: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogResponse {
    pub data: CatalogDto,
}

impl From<GetCatalogResponse> for CatalogResponse {
    fn from(response: GetCatalogResponse) -> Self {
        let catalog = response.data;
        Self {
            data: CatalogDto {
                categories: catalog.categories.iter().map(Into::into).collect(),
                subcategories: catalog.subcategories.iter().map(Into::into).collect(),
                accounts: catalog.accounts.iter().map(Into::into).collect(),
                cards: catalog.cards.iter().map(Into::into).collect(),
                ids_with_entries: response.ids_with_entries,
            },
        }
    }
}
