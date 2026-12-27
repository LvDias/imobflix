use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::door::no_site;
use super::look::{ShownLook, arrange};
use super::ports::{
    Broker, Category, Highlights, ListingCard, ListingFilter, ListingPage, ListingSort, Purpose,
    ShownCounts, SiteListing, SiteListings,
};
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::listing_code::number_at_the_end;

const PER_PAGE: u32 = 12;
const SIMILAR: u32 = 3;

#[derive(Debug, Clone, Default)]
pub struct ListingsRequest {
    pub purpose: Option<Purpose>,
    pub category: Option<Category>,
    pub city: Option<String>,
    pub district: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub min_bedrooms: Option<i16>,
    pub min_parking_spaces: Option<i16>,
    pub sort: ListingSort,
    pub page: Option<u32>,
}

pub struct ShownHome {
    pub counts: ShownCounts,
    pub highlights: Highlights,
    pub look: ShownLook,
}

pub struct ListedPage {
    pub page: ListingPage,
    pub meta: PageMeta,
    pub purpose: Purpose,
    pub purposes: Vec<(Purpose, u64)>,
}

pub struct ListingWithSimilar {
    pub listing: SiteListing,
    pub similar: Vec<ListingCard>,
}

/// The same reading for the public and for the preview. Whether they may is of the door.
#[derive(Clone)]
pub struct SitePages {
    listings: Arc<dyn SiteListings>,
}

impl SitePages {
    pub fn new(listings: Arc<dyn SiteListings>) -> Self {
        Self { listings }
    }

    pub async fn home(&self, site: &Site, broker: &Broker) -> Result<ShownHome, UseCaseError> {
        let counts = self.listings.counts(site.workspace_id).await?;
        let mut highlights = self.listings.highlights(site.workspace_id).await?;
        let keys = site.look.photo_keys();
        let photos = match keys.is_empty() {
            true => Vec::new(),
            false => self.listings.keyed_photos(site.workspace_id, &keys).await?,
        };
        let look = arrange(site, broker, &counts, &mut highlights, &photos);
        Ok(ShownHome {
            counts,
            highlights,
            look,
        })
    }

    pub async fn list(
        &self,
        workspace_id: Uuid,
        request: ListingsRequest,
    ) -> Result<ListedPage, UseCaseError> {
        let page = PageRequest::new(request.page, Some(PER_PAGE))?;
        check(&request)?;
        let purposes = self.listings.counts(workspace_id).await?.purposes;
        let has = |purpose| purposes.iter().any(|(one, _)| *one == purpose);
        let purpose = match request.purpose {
            Some(purpose) => purpose,
            None if has(Purpose::Rent) && !has(Purpose::Sale) => Purpose::Rent,
            None => Purpose::Sale,
        };
        let filter = ListingFilter {
            purpose,
            category: request.category,
            city: filled(request.city),
            district: filled(request.district),
            min_price_cents: request.min_price_cents,
            max_price_cents: request.max_price_cents,
            min_bedrooms: request.min_bedrooms,
            min_parking_spaces: request.min_parking_spaces,
            sort: request.sort,
        };
        let listed = self.listings.page(workspace_id, &filter, page).await?;
        Ok(ListedPage {
            meta: page.meta(listed.total),
            page: listed,
            purpose,
            purposes,
        })
    }

    pub async fn listing(
        &self,
        workspace_id: Uuid,
        code: &str,
    ) -> Result<ListingWithSimilar, UseCaseError> {
        let number = number_at_the_end(code).ok_or_else(no_site)?;
        let listing = self.listings.find(workspace_id, number).await?;
        let listing = listing.ok_or_else(no_site)?;
        let similar = self.listings.similar(workspace_id, number, SIMILAR).await?;
        Ok(ListingWithSimilar { listing, similar })
    }
}

fn check(request: &ListingsRequest) -> Result<(), UseCaseError> {
    let is_below_zero = |cents: Option<i64>| cents.is_some_and(|cents| cents < 0);
    let is_out = |least: Option<i16>| least.is_some_and(|least| !(1..=4).contains(&least));
    for (field, is_wrong, message) in [
        (
            "min_price_cents",
            is_below_zero(request.min_price_cents),
            "Informe um valor igual ou maior que zero.",
        ),
        (
            "max_price_cents",
            is_below_zero(request.max_price_cents),
            "Informe um valor igual ou maior que zero.",
        ),
        (
            "min_bedrooms",
            is_out(request.min_bedrooms),
            "Escolha de 1 a 4 quartos.",
        ),
        (
            "min_parking_spaces",
            is_out(request.min_parking_spaces),
            "Escolha de 1 a 4 vagas.",
        ),
    ] {
        if is_wrong {
            return Err(UseCaseError::validation(field, message));
        }
    }
    Ok(())
}

fn filled(value: Option<String>) -> Option<String> {
    let value = value.map(|value| value.trim().to_string());
    value.filter(|value| !value.is_empty())
}
