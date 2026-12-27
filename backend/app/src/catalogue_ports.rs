use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use auth::{
    AuthContext, CatalogueBroker, ListedBroker, MissingBrokerItem, MissingCatalogueItem,
    PublishingItem, RateLimit, RateLimiter,
};
use catalogue::{
    AccessNumber, AreaUnit, Broker, BrokerDirectory, CatalogueContext, CatalogueLimits,
    CataloguePhoto, CataloguePorts, CatalogueReader, CatalogueSwitches, Category, City, Creci,
    DeskDraft, DeskFilter, DeskImage, DeskOffer, DeskPhoto, DeskRow, EpochCause, FullAddress,
    ImageSize, ListedAccount, MissingItem, Offer, OfferAccess, OfferAudience, OfferCaptor,
    OfferCard, OfferDesk, OfferFilter, OfferHold, OfferPage, OfferPlaces, OfferReader, OfferSort,
    OwnProperty, PropertyTax, ReleasedAddress, SaveOffer, TaxPeriod,
};
use properties::catalogue_desk::{self, CatalogueDeskUseCases, DeskRowView};
use properties::catalogue_reader::{
    OfferedCaptor, OfferedCard, OfferedCity, OfferedFilter, OfferedHold, OfferedPhoto,
    OfferedProperties, OfferedProperty, OfferedSort,
};
use properties::postgres_catalogue_desk_repository::{self as captor_side, Cause};
use properties::postgres_catalogue_reader_repository::offered_properties;
use properties::{CatalogueViewer, PropertiesContext, SaveSiteListingRequest, TemporaryImages};
use shared_kernel::{Actor, PageRequest, UseCaseError, clock};
use sqlx::PgPool;
use time::{Date, Duration};
use uuid::Uuid;

use crate::site_ports::same_options;

/// The first line of criterion 31.
const PAGES_OF_LIST: RateLimit =
    RateLimit::rolling("catalogue_pages_of_list", 30, Duration::MINUTE);

/// Made also with the catalogue off: what was stored is still closed and cleaned.
pub fn context(
    auth: &AuthContext,
    properties: &PropertiesContext,
    switches: CatalogueSwitches,
) -> CatalogueContext {
    let offers = Arc::new(OffersOfProperties(offered_properties(properties)));
    CatalogueContext {
        pool: properties.pool.clone(),
        switches,
        ports: CataloguePorts {
            brokers: Arc::new(BrokersOfAuth(auth.clone())),
            offers: offers.clone(),
            addresses: offers,
            desk: Arc::new(DeskOfProperties(captor_side::catalogue_desk(properties))),
            accesses: Arc::new(AccessesOfProperties(properties.pool.clone())),
            limits: Arc::new(LimitsOfAuth {
                auth: auth.clone(),
                limiter: auth.rate_limiter(),
            }),
        },
    }
}

struct BrokersOfAuth(AuthContext);

#[async_trait]
impl BrokerDirectory for BrokersOfAuth {
    async fn taking_part(&self, listed: &[ListedAccount]) -> Result<Vec<Broker>, UseCaseError> {
        let listed: Vec<ListedBroker> = listed.iter().map(asked_account).collect();
        let found = self.0.catalogue_brokers(&listed).await?;
        Ok(found.into_iter().filter_map(broker).collect())
    }

    async fn member_of(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        self.0.member_of(workspace_id, user_id).await
    }

    async fn member_names(
        &self,
        workspace_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        self.0.member_names(workspace_id).await
    }

    async fn access_epochs(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, i64>, UseCaseError> {
        self.0.access_epochs(workspace_ids).await
    }

    async fn missing(&self, listed: &ListedAccount) -> Result<Vec<MissingItem>, UseCaseError> {
        let listed = asked_account(listed);
        let missing = self.0.missing_for_the_catalogue(&listed).await?;
        // An empty list would say that nothing is missing to an account that nothing brings in.
        let missing = missing.ok_or(UseCaseError::NotFound("catalogue"))?;
        Ok(missing.into_iter().map(missing_item).collect())
    }
}

fn asked_account(listed: &ListedAccount) -> ListedBroker {
    ListedBroker {
        workspace_id: listed.workspace_id,
        creci_state: listed.creci.state().into(),
        creci_number: listed.creci.number().into(),
    }
}

/// `None` for a CRECI without a number, which does not take part.
fn broker(found: CatalogueBroker) -> Option<Broker> {
    Some(Broker {
        workspace_id: found.workspace_id,
        professional_name: found.professional_name,
        creci: Creci::of_broker(
            &found.creci.state,
            &found.creci.number,
            found.creci.is_company,
        )?,
        is_company: found.creci.is_company,
        cities: found.cities,
    })
}

fn missing_item(item: MissingCatalogueItem) -> MissingItem {
    let item = match item {
        MissingCatalogueItem::ListedCreci => return MissingItem::ListedCreci,
        MissingCatalogueItem::CreciCheck => return MissingItem::CreciCheck,
        MissingCatalogueItem::Profile(MissingBrokerItem::ProfessionalName) => {
            return MissingItem::ProfessionalName;
        }
        MissingCatalogueItem::Profile(MissingBrokerItem::Publishing(item)) => item,
    };
    match item {
        PublishingItem::Document => MissingItem::Document,
        PublishingItem::Creci => MissingItem::Creci,
        PublishingItem::Photo => MissingItem::Photo,
        PublishingItem::Address => MissingItem::Address,
        PublishingItem::ServiceArea => MissingItem::ServiceArea,
    }
}

struct LimitsOfAuth {
    auth: AuthContext,
    limiter: Arc<RateLimiter>,
}

#[async_trait]
impl CatalogueLimits for LimitsOfAuth {
    async fn page_of_list(&self, user_id: Uuid) -> Result<(), UseCaseError> {
        let user = user_id.to_string();
        let limits = [(PAGES_OF_LIST, user.as_str())];
        let _ = self.limiter.reserve(&limits, clock::now()).await?;
        Ok(())
    }

    async fn creci_search(&self, workspace_id: Uuid, crecis: &[Creci]) -> Result<(), UseCaseError> {
        let crecis = crecis.iter().map(|creci| (creci.state(), creci.number()));
        let (auth, crecis) = (&self.auth, crecis.collect::<Vec<_>>());
        auth.count_creci_searches(workspace_id, &crecis, clock::now())
            .await
    }
}

/// The only place that makes a viewer, and only of who the door let in.
fn viewer(reader: &CatalogueReader) -> CatalogueViewer {
    CatalogueViewer::admitted(reader.workspace_id(), reader.captors().to_vec())
}

struct OffersOfProperties(OfferedProperties);

#[async_trait]
impl OfferReader for OffersOfProperties {
    async fn places(
        &self,
        reader: &CatalogueReader,
        city: Option<&City>,
    ) -> Result<OfferPlaces, UseCaseError> {
        let city = city.map(asked_city);
        let offers = &self.0.offers;
        let found = offers.places(&viewer(reader), city.as_ref()).await?;
        let cities = found.cities.into_iter().map(|city| City {
            state: city.state,
            name: city.name,
        });
        Ok(OfferPlaces {
            cities: cities.collect(),
            categories: found.categories.into_iter().map(shown_category).collect(),
            districts: found.districts,
        })
    }

    async fn page(
        &self,
        reader: &CatalogueReader,
        filter: &OfferFilter,
        page: u32,
    ) -> Result<OfferPage, UseCaseError> {
        let filter = OfferedFilter {
            city: asked_city(&filter.city),
            category: filter.category.map(asked_category),
            district: filter.district.clone(),
            min_price_cents: filter.min_price_cents,
            max_price_cents: filter.max_price_cents,
            min_bedrooms: filter.min_bedrooms,
            min_parking_spaces: filter.min_parking_spaces,
            sort: asked_sort(filter.sort),
        };
        let found = self.0.offers.page(&viewer(reader), &filter, page).await?;
        Ok(OfferPage {
            items: found.items.into_iter().map(card).collect(),
            total: found.total,
            has_more: found.has_more,
        })
    }

    async fn offer(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<Offer>, UseCaseError> {
        let found = self.0.offers.offer(&viewer(reader), offer_id).await?;
        Ok(found.map(offer))
    }

    async fn photo(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        catalogue_key: Uuid,
        width: u32,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        let viewer = viewer(reader);
        self.0.photo(&viewer, offer_id, catalogue_key, width).await
    }

    async fn captor_of(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<OfferCaptor>, UseCaseError> {
        let found = self.0.offers.captor_of(&viewer(reader), offer_id).await?;
        Ok(found.map(captor))
    }

    async fn captors_of(
        &self,
        reader: &CatalogueReader,
        offer_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, OfferCaptor>, UseCaseError> {
        let offers = &self.0.offers;
        let found = offers.captors_of(&viewer(reader), offer_ids).await?;
        let found = found.into_iter().map(|(id, found)| (id, captor(found)));
        Ok(found.collect())
    }
}

#[async_trait]
impl ReleasedAddress for OffersOfProperties {
    async fn read(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        asked_on: Date,
        reader_epoch: i64,
    ) -> Result<Option<FullAddress>, UseCaseError> {
        let (offers, viewer) = (&self.0.offers, viewer(reader));
        let found = offers.address(&viewer, offer_id, asked_on, reader_epoch);
        Ok(found.await?.map(|address| FullAddress {
            street: address.street,
            street_number: address.street_number,
            complement: address.complement,
            block: address.block,
            unit: address.unit,
            floor: address.floor,
            condominium_name: address.condominium_name,
            zip_code: address.zip_code,
            district: address.district,
            city: address.city,
            state: address.state,
        }))
    }
}

struct AccessesOfProperties(PgPool);

#[async_trait]
impl OfferAccess for AccessesOfProperties {
    async fn open(&self, reader: &CatalogueReader, offer_id: Uuid) -> Result<i64, UseCaseError> {
        captor_side::open_access(&self.0, &viewer(reader), offer_id).await
    }

    async fn current(
        &self,
        offer_id: Uuid,
        reader_workspace_id: Uuid,
        asked_on: Date,
    ) -> Result<Option<AccessNumber>, UseCaseError> {
        let found = captor_side::access_number(&self.0, offer_id, reader_workspace_id, asked_on);
        Ok(found.await?.map(|number| AccessNumber {
            epoch: number.epoch,
            cause: number.cause.map(shown_cause),
            had_authorization: number.had_authorization,
        }))
    }
}

struct DeskOfProperties(CatalogueDeskUseCases);

#[async_trait]
impl OfferDesk for DeskOfProperties {
    async fn list(
        &self,
        actor: &Actor,
        filter: &DeskFilter,
        page: PageRequest,
    ) -> Result<(Vec<DeskRow>, u64), UseCaseError> {
        let filter = catalogue_desk::DeskFilter {
            is_offered: filter.is_offered,
            only_ready: filter.only_ready,
            search: filter.search.clone(),
        };
        let (rows, total) = self.0.list.handle(actor, filter, page).await?;
        Ok((rows.into_iter().map(row).collect(), total))
    }

    async fn draft(&self, actor: &Actor, property_id: Uuid) -> Result<DeskDraft, UseCaseError> {
        let found = self.0.get_draft.handle(actor, property_id).await?;
        let photos = found.copy.photos.into_iter().zip(found.images);
        Ok(DeskDraft {
            row: row(found.row),
            title: found.copy.title,
            automatic_title: found.copy.automatic_title,
            description: found.copy.description,
            property_description: found.copy.property_description,
            photos: photos
                .map(|(shown, images)| DeskPhoto {
                    photo_id: shown.photo.record().id,
                    images: temporary(images),
                    is_chosen: shown.is_chosen,
                    caption: shown.caption,
                })
                .collect(),
            has_askers: found.has_askers,
            has_changed_text: found.copy.row.has_changed_text,
            new_photos: found.copy.row.new_photos,
            source_hash: found.copy.source_hash,
        })
    }

    async fn properties_of_codes(
        &self,
        actor: &Actor,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError> {
        let found = self.0.find_own.of_codes(actor, code_numbers).await?;
        let found = found.into_iter().map(|own| OwnProperty {
            property_id: own.property_id,
            code_number: own.code_number,
            title: own.title,
        });
        Ok(found.collect())
    }

    async fn to_confirm(&self, actor: &Actor) -> Result<u32, UseCaseError> {
        self.0.find_own.count_waiting(actor).await
    }

    async fn save(&self, actor: &Actor, offer: SaveOffer) -> Result<DeskRow, UseCaseError> {
        let photos = offer.photos.into_iter();
        let request = catalogue_desk::SaveOfferRequest {
            copy: SaveSiteListingRequest {
                property_id: offer.property_id,
                version: offer.version,
                source_hash: offer.source_hash,
                title: offer.title,
                description: offer.description,
                photos: photos
                    .map(|photo| properties::ChosenPhoto {
                        photo_id: photo.photo_id,
                        caption: photo.caption,
                    })
                    .collect(),
                is_checked: offer.is_checked,
                accepts_findings: offer.accepts_findings,
                seen_photo_ids: offer.seen_photo_ids,
                keeps_new_photos: offer.keeps_new_photos,
            },
            is_on_site: offer.is_on_site,
            audience: offer.audience.map(|audience| match audience {
                OfferAudience::Everyone => catalogue_desk::OfferAudience::Everyone,
                OfferAudience::Chosen(readers) => catalogue_desk::OfferAudience::Chosen(readers),
            }),
            confirms_partners: offer.confirms_partners,
        };
        self.0.save.handle(actor, request).await.map(row)
    }

    async fn take_out(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<DeskRow, UseCaseError> {
        let taken_out = self.0.take_out.handle(actor, property_id, version);
        taken_out.await.map(row)
    }

    async fn confirm_everyone(
        &self,
        actor: &Actor,
        offers: &[(Uuid, i64)],
    ) -> Result<Vec<DeskRow>, UseCaseError> {
        let confirmed = self.0.confirm.everyone(actor, offers).await?;
        Ok(confirmed.into_iter().map(row).collect())
    }

    async fn confirm_chosen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
        readers: &[Uuid],
    ) -> Result<DeskRow, UseCaseError> {
        let confirm = &self.0.confirm;
        let confirmed = confirm.chosen(actor, property_id, version, readers);
        confirmed.await.map(row)
    }
}

same_options!(shown_category: properties::Category => Category {
    Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store,
    FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm,
});
same_options!(asked_category: Category => properties::Category {
    Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store,
    FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm,
});
same_options!(shown_unit: properties::AreaUnit => AreaUnit { SquareMeter, Hectare });
same_options!(shown_period: properties::TaxPeriod => TaxPeriod { Monthly, Yearly });
same_options!(asked_sort: OfferSort => OfferedSort { Newest, PriceAsc, PriceDesc, AreaDesc });
same_options!(shown_cause: Cause => EpochCause { AuthorizationOrOwner, Address, Audience, OfferClosed });
same_options!(hold_of_reader: OfferedHold => OfferHold {
    Restored, Sold, Rented, OffMarket, NoAuthorization, AuthorizationWithoutFile,
    PartnersNotConfirmed, NoPrice, NoPhoto, NotChecked, Held,
});
same_options!(hold_of_desk: catalogue_desk::OfferHold => OfferHold {
    Restored, Sold, Rented, OffMarket, NoAuthorization, AuthorizationWithoutFile,
    PartnersNotConfirmed, NoPrice, NoPhoto, NotChecked, Held,
});

fn captor(found: OfferedCaptor) -> OfferCaptor {
    OfferCaptor {
        workspace_id: found.workspace_id,
        code_number: found.code_number,
        is_reserved: found.is_reserved,
    }
}

fn asked_city(city: &City) -> OfferedCity {
    OfferedCity {
        state: city.state.clone(),
        name: city.name.clone(),
    }
}

fn card(found: OfferedCard) -> OfferCard {
    OfferCard {
        offer_id: found.offer_id,
        captor_workspace_id: found.captor_workspace_id,
        code_number: found.code_number,
        title: found.title,
        category: shown_category(found.category),
        state: found.state,
        city: found.city,
        district: found.district,
        is_reserved: found.is_reserved,
        price_cents: found.price_cents,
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

fn offer(found: OfferedProperty) -> Offer {
    Offer {
        card: card(found.card),
        description: found.description,
        accepts_financing: found.accepts_financing,
        accepts_exchange: found.accepts_exchange,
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
        offered_on: found.offered_on,
        holds: found.holds.into_iter().map(hold_of_reader).collect(),
    }
}

fn photo(found: OfferedPhoto) -> CataloguePhoto {
    CataloguePhoto {
        catalogue_key: found.catalogue_key,
        caption: found.caption,
        sizes: found.sizes.into_iter().map(size).collect(),
    }
}

fn row(found: DeskRowView) -> DeskRow {
    let DeskRowView { row, cover } = found;
    let offer = row.offer.map(|offer| DeskOffer {
        offer_id: offer.offer_id,
        audience: match offer.audience {
            catalogue_desk::OfferAudience::Everyone => OfferAudience::Everyone,
            catalogue_desk::OfferAudience::Chosen(readers) => OfferAudience::Chosen(readers),
        },
        restored_from: offer.restored_from,
    });
    DeskRow {
        property_id: row.property_id,
        code_number: row.code_number,
        title: row.title,
        cover: temporary(cover),
        price_cents: row.price_cents,
        is_reserved: row.is_reserved,
        is_on_site: row.is_on_site,
        offer,
        holds: row.holds.into_iter().map(hold_of_desk).collect(),
        authorization_ends_on: row.authorization_ends_on,
        version: row.version,
    }
}

fn temporary(images: TemporaryImages) -> Vec<DeskImage> {
    let images = images.into_iter().map(|(version, url)| DeskImage {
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
