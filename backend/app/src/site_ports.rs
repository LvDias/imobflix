use std::sync::Arc;

use async_trait::async_trait;
use auth::{AuthContext, CreciCheckAnswer, MissingBrokerItem, PublicBroker, PublishingItem};
use customers::CustomersContext;
use properties::{PropertiesContext, PublishedListings, SiteListingUseCases};
use shared_kernel::{Actor, OpenedFile, PageRequest, UseCaseError};
use sites::{
    AreaUnit, Broker, BrokerCreci, BrokerDirectory, Category, DraftPhoto, Guarantee, Highlights,
    ImageSize, KeyedPhoto, ListingAddress, ListingCard, ListingCounts, ListingDesk, ListingDraft,
    ListingFacets, ListingFilter, ListingPage, ListingRow, ListingRowFilter, ListingSort,
    MissingItem, PlaceCount, PortraitPreparer, PreparedImage, PropertyHold, PropertyTax, Purpose,
    PurposeHold, PurposeState, RentTerms, SaleTerms, SaveListing, ShownCounts, ShownPhoto,
    SiteAccounts, SiteListing, SiteListings, SitePhoto, SitePorts, SiteSwitches, SitesContext,
    TaxPeriod, TemporaryImage,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use crate::site_form::FormOfSites;

/// In milliseconds, of each query.
const QUERY_TIME: &str = "3000";

/// Of who has no login: many visitors never take the connections of who works. None opens before it is used.
pub fn public_pool(pool: &PgPool) -> PgPool {
    let options = (*pool.connect_options())
        .clone()
        .options([("statement_timeout", QUERY_TIME)]);
    PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_lazy_with(options)
}

/// `None` with the switch off, and also without the properties: a site has nothing else to show.
pub fn context(
    auth: &AuthContext,
    properties: &PropertiesContext,
    customers: &CustomersContext,
    switches: SiteSwitches,
    public_pool: PgPool,
    web_url: &str,
) -> Option<SitesContext> {
    if !switches.is_enabled || !auth.properties_enabled() {
        return None;
    }
    let needs_check = switches.accounts == SiteAccounts::Checked;
    let ports = |pool: PgPool| SitePorts {
        brokers: Arc::new(BrokersOfSites {
            auth: auth.clone().reading_through(pool.clone()),
            needs_check,
        }),
        listings: Arc::new(ListingsOfSites(properties::published_listings(
            pool.clone(),
            properties.storage.clone(),
        ))),
        forms: Arc::new(FormOfSites(customers::broker_form(
            &CustomersContext {
                pool,
                ..customers.clone()
            },
            web_url,
        ))),
    };
    Some(SitesContext {
        pool: properties.pool.clone(),
        encryption: customers.encryption.clone(),
        storage: properties.storage.clone(),
        switches,
        of_panel: ports(properties.pool.clone()),
        of_public: ports(public_pool.clone()),
        public_pool,
        desk: Arc::new(DeskOfSites(properties::site_listings(properties))),
        portraits: Arc::new(PortraitsOfSites),
    })
}

struct BrokersOfSites {
    auth: AuthContext,
    /// Everybody has to be checked. With a list written by hand, only who is barred is out.
    needs_check: bool,
}

#[async_trait]
impl BrokerDirectory for BrokersOfSites {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Broker>, UseCaseError> {
        let found = self.auth.public_broker(workspace_id).await?;
        Ok(found.map(|found| broker(found, self.needs_check)))
    }

    async fn photo(&self, workspace_id: Uuid) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.auth.broker_photo(workspace_id).await
    }
}

fn broker(found: PublicBroker, needs_check: bool) -> Broker {
    // The switch of the review does not matter here: who is barred stays barred without it.
    let is_out = match found.creci_check {
        CreciCheckAnswer::Checked { .. } => false,
        CreciCheckAnswer::Barred => true,
        CreciCheckAnswer::NotChecked => needs_check,
    };
    let missing = found.missing.into_iter().map(|item| match item {
        MissingBrokerItem::ProfessionalName => MissingItem::ProfessionalName,
        MissingBrokerItem::Publishing(PublishingItem::Document) => MissingItem::Document,
        MissingBrokerItem::Publishing(PublishingItem::Creci) => MissingItem::Creci,
        MissingBrokerItem::Publishing(PublishingItem::Photo) => MissingItem::Photo,
        MissingBrokerItem::Publishing(PublishingItem::Address) => MissingItem::Address,
        MissingBrokerItem::Publishing(PublishingItem::ServiceArea) => MissingItem::ServiceArea,
    });
    Broker {
        user_id: found.user_id,
        professional_name: found.professional_name,
        creci: found.creci.map(|creci| BrokerCreci {
            number: creci.number,
            state: creci.state,
            is_company: creci.is_company,
        }),
        presentation: found.presentation,
        cities: found.cities,
        neighborhoods: found.neighborhoods,
        specialties: found.specialties,
        languages: found.languages,
        photo_key: found.photo_key,
        missing: missing
            .chain(is_out.then_some(MissingItem::CreciCheck))
            .collect(),
    }
}

struct ListingsOfSites(PublishedListings);

#[async_trait]
impl SiteListings for ListingsOfSites {
    async fn counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError> {
        let counts = self.0.counts(workspace_id).await?;
        let purposes = [
            (Purpose::Sale, counts.for_sale),
            (Purpose::Rent, counts.for_rent),
        ];
        Ok(ShownCounts {
            total: counts.total,
            purposes: purposes
                .into_iter()
                .filter(|(_, count)| *count > 0)
                .collect(),
        })
    }

    async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<ListingPage, UseCaseError> {
        let found = self
            .0
            .page(workspace_id, &asked_filter(filter), page)
            .await?;
        let categories = found.facets.categories.into_iter();
        Ok(ListingPage {
            items: cards(found.items),
            total: found.total,
            facets: ListingFacets {
                categories: categories
                    .map(|(category, count)| (shown_category(category), count))
                    .collect(),
                cities: places(found.facets.cities),
                districts: places(found.facets.districts),
            },
        })
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        code_number: i32,
    ) -> Result<Option<SiteListing>, UseCaseError> {
        Ok(self.0.find(workspace_id, code_number).await?.map(listing))
    }

    async fn similar(
        &self,
        workspace_id: Uuid,
        code_number: i32,
        limit: u32,
    ) -> Result<Vec<ListingCard>, UseCaseError> {
        let found = self.0.similar(workspace_id, code_number, limit).await?;
        Ok(cards(found))
    }

    async fn highlights(&self, workspace_id: Uuid) -> Result<Highlights, UseCaseError> {
        let (are_chosen, items) = self.0.highlights(workspace_id).await?;
        Ok(Highlights {
            are_chosen,
            items: cards(items),
        })
    }

    async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError> {
        let addresses = self.0.addresses(workspace_id).await?.into_iter();
        Ok(addresses
            .map(|address| ListingAddress {
                code_number: address.code_number,
                title: address.title,
                changed_at: address.changed_at,
            })
            .collect())
    }

    async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError> {
        let found = self.0.keyed_photos(workspace_id, public_keys).await?;
        let photos = found.into_iter().map(|found| KeyedPhoto {
            public_key: found.public_key,
            code_number: found.code_number,
            shown: found.shown.map(|shown| ShownPhoto {
                title: shown.title,
                photo: photo(shown.photo),
            }),
        });
        Ok(photos.collect())
    }

    async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.0.account_of_photo(public_key).await
    }

    async fn photo(
        &self,
        public_key: Uuid,
        width: u32,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        self.0.photo(public_key, width).await
    }
}

struct DeskOfSites(SiteListingUseCases);

#[async_trait]
impl ListingDesk for DeskOfSites {
    async fn counts(&self, actor: &Actor) -> Result<ListingCounts, UseCaseError> {
        let counts = self.0.count.handle(actor).await?;
        Ok(ListingCounts {
            chosen: counts.chosen,
            shown: counts.shown,
            shown_for_sale: counts.shown_for_sale,
            shown_for_rent: counts.shown_for_rent,
            with_hold: counts.with_hold,
            waiting_check: counts.waiting_check,
        })
    }

    async fn list(
        &self,
        actor: &Actor,
        filter: &ListingRowFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError> {
        let filter = properties::ListingRowFilter {
            is_chosen: filter.is_chosen,
            only_ready: filter.only_ready,
            has_hold: filter.has_hold,
            search: filter.search.clone(),
        };
        let found = self.0.list.handle(actor, filter, page).await?;
        let rows = found.data.into_iter();
        let rows = rows.map(|view| row(view.row, view.cover)).collect();
        Ok((rows, found.meta.total))
    }

    async fn draft(&self, actor: &Actor, property_id: Uuid) -> Result<ListingDraft, UseCaseError> {
        let found = self.0.get_draft.handle(actor, property_id).await?;
        let photos = found.draft.photos.into_iter().zip(found.images);
        Ok(ListingDraft {
            row: row(found.draft.row, found.cover),
            title: found.draft.title,
            automatic_title: found.draft.automatic_title,
            description: found.draft.description,
            property_description: found.draft.property_description,
            photos: photos
                .map(|(shown, images)| DraftPhoto {
                    photo_id: shown.photo.record().id,
                    images: temporary(images),
                    is_chosen: shown.is_chosen,
                    caption: shown.caption,
                })
                .collect(),
            source_hash: found.draft.source_hash,
        })
    }

    async fn save(&self, actor: &Actor, listing: SaveListing) -> Result<ListingRow, UseCaseError> {
        let photos = listing.photos.into_iter();
        let request = properties::SaveSiteListingRequest {
            property_id: listing.property_id,
            version: listing.version,
            source_hash: listing.source_hash,
            title: listing.title,
            description: listing.description,
            photos: photos
                .map(|photo| properties::ChosenPhoto {
                    photo_id: photo.photo_id,
                    caption: photo.caption,
                })
                .collect(),
            is_checked: listing.is_checked,
            accepts_findings: listing.accepts_findings,
            seen_photo_ids: listing.seen_photo_ids,
            keeps_new_photos: listing.keeps_new_photos,
        };
        let view = self.0.save.handle(actor, request).await?;
        Ok(row(view.row, view.cover))
    }

    async fn take_off(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<ListingRow, UseCaseError> {
        let view = self.0.take_off.handle(actor, property_id, version).await?;
        Ok(row(view.row, view.cover))
    }

    async fn highlight(&self, actor: &Actor, property_ids: &[Uuid]) -> Result<(), UseCaseError> {
        self.0.highlight.handle(actor, property_ids).await
    }
}

struct PortraitsOfSites;

#[async_trait]
impl PortraitPreparer for PortraitsOfSites {
    async fn prepare(
        &self,
        photo: Vec<u8>,
        widths: &[u32],
    ) -> Result<Vec<PreparedImage>, UseCaseError> {
        let prepared = properties::prepare_portrait(photo, widths.to_vec()).await?;
        let prepared = prepared.into_iter().map(|image| PreparedImage {
            size: size(image.version),
            bytes: image.webp,
        });
        Ok(prepared.collect())
    }
}

/// Between two lists of the same options. One without a pair does not compile.
macro_rules! same_options {
    ($name:ident: $from:ty => $to:ty { $($option:ident),+ $(,)? }) => {
        fn $name(option: $from) -> $to {
            match option {
                $(<$from>::$option => <$to>::$option),+
            }
        }
    };
}
pub(crate) use same_options;

same_options!(shown_category: properties::Category => Category {
    Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store,
    FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm,
});
same_options!(asked_category: Category => properties::Category {
    Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store,
    FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm,
});
same_options!(shown_guarantee: properties::Guarantee => Guarantee {
    Deposit, Guarantor, RentInsurance, CapitalizationBond, InvestmentFundShares,
});
same_options!(shown_unit: properties::AreaUnit => AreaUnit { SquareMeter, Hectare });
same_options!(shown_period: properties::TaxPeriod => TaxPeriod { Monthly, Yearly });
same_options!(shown_purpose: properties::PriceKind => Purpose { Sale, Rent });
same_options!(asked_purpose: Purpose => properties::PriceKind { Sale, Rent });
same_options!(asked_sort: ListingSort => properties::ListingSort {
    Newest, PriceAsc, PriceDesc, AreaDesc,
});
same_options!(shown_hold: properties::PropertyHold => PropertyHold {
    Sold, Rented, OffMarket, NoPhoto, NotChecked,
});
same_options!(shown_purpose_hold: properties::PurposeHold => PurposeHold {
    NoPrice, NoAuthorization, AuthorizationForOtherPurpose, AuthorizationNotStarted,
    AuthorizationOver, AuthorizationWithoutFile,
});

fn asked_filter(filter: &ListingFilter) -> properties::ListingFilter {
    properties::ListingFilter {
        purpose: asked_purpose(filter.purpose),
        category: filter.category.map(asked_category),
        city: filter.city.clone(),
        district: filter.district.clone(),
        min_price_cents: filter.min_price_cents,
        max_price_cents: filter.max_price_cents,
        min_bedrooms: filter.min_bedrooms,
        min_parking_spaces: filter.min_parking_spaces,
        sort: asked_sort(filter.sort),
    }
}

fn places(found: Vec<properties::PlaceCount>) -> Vec<PlaceCount> {
    let found = found.into_iter().map(|place| PlaceCount {
        name: place.name,
        count: place.count,
    });
    found.collect()
}

fn cards(found: Vec<properties::ListingCard>) -> Vec<ListingCard> {
    found.into_iter().map(card).collect()
}

fn card(found: properties::ListingCard) -> ListingCard {
    ListingCard {
        property_id: found.property_id,
        code_number: found.code_number,
        title: found.title,
        category: shown_category(found.category),
        state: found.state,
        city: found.city,
        district: found.district,
        is_reserved: found.is_reserved,
        sale: found.sale.map(|sale| SaleTerms {
            price_cents: sale.price_cents,
            accepts_financing: sale.accepts_financing,
            accepts_exchange: sale.accepts_exchange,
        }),
        rent: found.rent.map(|rent| RentTerms {
            rent_cents: rent.rent_cents,
            guarantees: rent.guarantees.into_iter().map(shown_guarantee).collect(),
            available_from: rent.available_from,
        }),
        private_area: found.private_area,
        total_area: found.total_area,
        area_unit: shown_unit(found.category.total_area_unit()),
        bedrooms: found.bedrooms,
        suites: found.suites,
        bathrooms: found.bathrooms,
        parking_spaces: found.parking_spaces,
        cover: photo(found.cover),
    }
}

fn listing(found: properties::SiteListing) -> SiteListing {
    SiteListing {
        card: card(found.card),
        description: found.description,
        condominium_fee_cents: found.condominium_fee_cents,
        property_tax: found.property_tax.map(|tax| PropertyTax {
            amount_cents: tax.amount_cents,
            period: shown_period(tax.period),
        }),
        rooms: found.rooms,
        floors: found.floors,
        built_in: found.built_in,
        furnished: found.furnished,
        private_bathroom: found.private_bathroom,
        photos: found.photos.into_iter().map(photo).collect(),
        published_at: found.published_at,
        changed_at: found.changed_at,
    }
}

fn row(found: properties::ListingRow, cover: properties::TemporaryImages) -> ListingRow {
    let purposes = found.purposes.into_iter().map(|state| PurposeState {
        purpose: shown_purpose(state.purpose),
        price_cents: state.price_cents,
        holds: state.holds.into_iter().map(shown_purpose_hold).collect(),
        authorization_ends_on: state.authorization_ends_on,
    });
    ListingRow {
        property_id: found.property_id,
        code_number: found.code_number,
        title: found.title,
        cover: temporary(cover),
        is_chosen: found.is_chosen,
        is_reserved: found.is_reserved,
        holds: found.holds.into_iter().map(shown_hold).collect(),
        purposes: purposes.collect(),
        highlight_position: found.highlight_position,
        has_changed_text: found.has_changed_text,
        new_photos: found.new_photos,
        version: found.version,
    }
}

fn photo(found: properties::SitePhoto) -> SitePhoto {
    SitePhoto {
        public_key: found.public_key,
        caption: found.caption,
        sizes: found.sizes.into_iter().map(size).collect(),
    }
}

fn temporary(images: properties::TemporaryImages) -> Vec<TemporaryImage> {
    let images = images.into_iter().map(|(version, url)| TemporaryImage {
        size: size(version),
        url,
    });
    images.collect()
}

fn size(version: properties::PhotoVersion) -> ImageSize {
    ImageSize {
        width: version.width,
        height: version.height,
    }
}
