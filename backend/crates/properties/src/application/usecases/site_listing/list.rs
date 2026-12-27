use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::{ListingRowView, SiteListingDesk, allow};
use crate::application::repositories::traits::ListingRowFilter;
use crate::application::usecases::property::list::code_number;
use crate::enterprise::value_objects::text;

pub struct ListSiteListingsResponse {
    pub data: Vec<ListingRowView>,
    pub meta: PageMeta,
}

pub struct ListSiteListingsUseCase {
    desk: SiteListingDesk,
}

impl ListSiteListingsUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        filter: ListingRowFilter,
        page: PageRequest,
    ) -> Result<ListSiteListingsResponse, UseCaseError> {
        allow(actor)?;
        let filter = ListingRowFilter {
            search: text::line("search", filter.search, text::TITLE)?,
            ..filter
        };
        let code = filter.search.as_deref().and_then(code_number);
        let (rows, total) = self
            .desk
            .site_listing_repository
            .rows(actor.workspace_id(), &filter, code, page)
            .await?;
        let mut data = Vec::with_capacity(rows.len());
        for row in rows {
            data.push(self.desk.view(row).await?);
        }
        Ok(ListSiteListingsResponse {
            data,
            meta: page.meta(total),
        })
    }
}
