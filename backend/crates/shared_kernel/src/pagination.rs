use serde::Serialize;
use utoipa::ToSchema;

use crate::UseCaseError;

const DEFAULT_PAGE: u32 = 1;
const DEFAULT_PER_PAGE: u32 = 20;
const MAX_PER_PAGE: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub page: u32,
    pub per_page: u32,
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            page: DEFAULT_PAGE,
            per_page: DEFAULT_PER_PAGE,
        }
    }
}

impl PageRequest {
    pub fn new(page: Option<u32>, per_page: Option<u32>) -> Result<Self, UseCaseError> {
        let page = page.unwrap_or(DEFAULT_PAGE);
        let per_page = per_page.unwrap_or(DEFAULT_PER_PAGE);
        if page < 1 {
            return Err(UseCaseError::validation(
                "page",
                "A página deve ser 1 ou maior.",
            ));
        }
        if !(1..=MAX_PER_PAGE).contains(&per_page) {
            return Err(UseCaseError::validation(
                "per_page",
                "Itens por página deve ficar entre 1 e 100.",
            ));
        }
        Ok(Self { page, per_page })
    }

    pub fn limit(&self) -> i64 {
        i64::from(self.per_page)
    }

    pub fn offset(&self) -> i64 {
        i64::from(self.page - 1) * i64::from(self.per_page)
    }

    pub fn meta(&self, total: u64) -> PageMeta {
        PageMeta {
            page: self.page,
            per_page: self.per_page,
            total,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct PageMeta {
    pub page: u32,
    pub per_page: u32,
    pub total: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_first_page_of_twenty() {
        assert_eq!(
            PageRequest::new(None, None).unwrap(),
            PageRequest::default()
        );
        assert_eq!(PageRequest::default().per_page, 20);
    }

    #[test]
    fn rejects_per_page_above_100_on_the_per_page_field() {
        let error = PageRequest::new(None, Some(101)).unwrap_err();
        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some("per_page"));
        assert!(PageRequest::new(None, Some(100)).is_ok());
        assert!(PageRequest::new(None, Some(0)).is_err());
        assert_eq!(
            PageRequest::new(Some(0), None)
                .unwrap_err()
                .body()
                .error
                .field
                .as_deref(),
            Some("page")
        );
    }

    #[test]
    fn computes_offset() {
        assert_eq!(PageRequest::new(Some(3), Some(10)).unwrap().offset(), 20);
    }
}
