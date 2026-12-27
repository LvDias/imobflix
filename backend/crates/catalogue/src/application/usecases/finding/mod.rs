use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

use crate::application::door::{CatalogueDoor, LOOK, not_found};
use crate::application::ports::{
    Broker, BrokerDirectory, CatalogueLimits, City, Offer, OfferFilter, OfferPage, OfferPlaces,
    OfferReader,
};
use crate::application::repositories::traits::CountingRepository;
use crate::application::switches::ReadingLimits;
use crate::application::usecases::request::{AddressRequests, SentRequest};

const PHOTOS_AT_A_TIME: usize = 10;
const LARGEST_PHOTO: u32 = 1_024;

/// Each photo is read whole into the memory. Apart from the room of the sites, so that neither stops the other.
#[derive(Clone)]
pub struct PhotoRoom(Arc<Semaphore>);

impl Default for PhotoRoom {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(PHOTOS_AT_A_TIME)))
    }
}

pub struct ShownPlaces {
    pub places: OfferPlaces,
    pub first_city: Option<City>,
}

pub struct ShownPage {
    pub number: u32,
    pub page: OfferPage,
    /// Among them, the captor of each card.
    pub brokers: Vec<Broker>,
}

pub struct ShownOffer {
    pub offer: Offer,
    pub captor: Broker,
    pub is_mine: bool,
    /// The last one of this account.
    pub request: Option<SentRequest>,
}

impl PhotoRoom {
    fn enter(&self) -> Result<SemaphorePermit<'_>, UseCaseError> {
        self.0.try_acquire().map_err(|_| UseCaseError::Busy {
            retry_after: Duration::SECOND,
        })
    }
}

/// The side of the reader. What was sent is read only after the door, as in the desk.
#[derive(Clone)]
pub struct Finding {
    pub door: CatalogueDoor,
    pub brokers: Arc<dyn BrokerDirectory>,
    pub offers: Arc<dyn OfferReader>,
    pub limits: Arc<dyn CatalogueLimits>,
    pub counting: Arc<dyn CountingRepository>,
    pub requests: AddressRequests,
    pub numbers: ReadingLimits,
    pub room: PhotoRoom,
}

impl Finding {
    pub async fn places(
        &self,
        actor: &Actor,
        city: impl FnOnce() -> Result<Option<City>, UseCaseError>,
    ) -> Result<ShownPlaces, UseCaseError> {
        let entered = self.door.enter(actor, LOOK).await?;
        let city = city()?;
        self.limits.page_of_list(actor.user_id()).await?;
        let places = self.offers.places(&entered.reader, city.as_ref()).await?;
        let own = captor(&entered.brokers, actor.workspace_id())?;
        let named = |name: &String| {
            let name = name.to_lowercase();
            let mut cities = places.cities.iter();
            cities.find(|city| city.name.to_lowercase() == name)
        };
        let first_city = own.cities.iter().find_map(named);
        let first_city = first_city.or(places.cities.first()).cloned();
        Ok(ShownPlaces { places, first_city })
    }

    pub async fn list(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<(OfferFilter, u32), UseCaseError>,
    ) -> Result<ShownPage, UseCaseError> {
        let entered = self.door.enter(actor, LOOK).await?;
        let (filter, number) = request()?;
        self.limits.page_of_list(actor.user_id()).await?;
        let page = self.offers.page(&entered.reader, &filter, number).await?;
        let shown: Vec<Uuid> = page.items.iter().map(|card| card.offer_id).collect();
        self.counting
            .count_page(actor.workspace_id(), &shown, &self.numbers, clock::now())
            .await?;
        Ok(ShownPage {
            number,
            page,
            brokers: entered.brokers,
        })
    }

    pub async fn open(&self, actor: &Actor, offer_id: Uuid) -> Result<ShownOffer, UseCaseError> {
        let entered = self.door.enter(actor, LOOK).await?;
        let offer = self.offers.offer(&entered.reader, offer_id).await?;
        let offer = offer.ok_or_else(not_found)?;
        let captor = captor(&entered.brokers, offer.card.captor_workspace_id)?.clone();
        let workspace_id = actor.workspace_id();
        let is_mine = captor.workspace_id == workspace_id;
        let mut request = None;
        if !is_mine {
            let member_id = self.brokers.member_of(workspace_id, actor.user_id());
            let member_id = member_id.await?.ok_or(UseCaseError::Forbidden)?;
            self.counting
                .count_opening(
                    workspace_id,
                    member_id,
                    offer_id,
                    &self.numbers,
                    clock::now(),
                )
                .await?;
            request = self.requests.latest(&entered, offer_id).await?;
        }
        Ok(ShownOffer {
            offer,
            captor,
            is_mine,
            request,
        })
    }

    /// The cover of one that was shown or opened today or yesterday, and the others of one that was opened then: a page
    /// opened just before midnight still has its photos.
    pub async fn photo(
        &self,
        actor: &Actor,
        (offer_id, catalogue_key, width): (Uuid, Uuid, u32),
    ) -> Result<Vec<u8>, UseCaseError> {
        let entered = self.door.enter(actor, LOOK).await?;
        let offer = self.offers.offer(&entered.reader, offer_id).await?;
        let card = offer.ok_or_else(not_found)?.card;
        let workspace_id = actor.workspace_id();
        let since = clock::business_date(clock::now()) - Duration::DAY;
        let is_cover = card.cover.catalogue_key == catalogue_key;
        let may_read = card.captor_workspace_id == workspace_id
            || self
                .counting
                .was_opened(workspace_id, offer_id, since)
                .await?
            || is_cover
                && self
                    .counting
                    .was_shown(workspace_id, offer_id, since)
                    .await?;
        if !may_read || width > LARGEST_PHOTO {
            return Err(not_found());
        }
        let _place = self.room.enter()?;
        let photo = self
            .offers
            .photo(&entered.reader, offer_id, catalogue_key, width);
        photo.await?.ok_or_else(not_found)
    }
}

/// The gate only answers offers of who takes part, so one without its captor is a mistake of ours.
pub fn captor(brokers: &[Broker], workspace_id: Uuid) -> Result<&Broker, UseCaseError> {
    let mut brokers = brokers.iter();
    brokers
        .find(|broker| broker.workspace_id == workspace_id)
        .ok_or_else(|| {
            UseCaseError::Internal("an offer of the catalogue without its captor".into())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_photos_are_read_at_a_time_and_the_next_one_does_not_wait() {
        let room = PhotoRoom::default();
        let mut reading: Vec<_> = (0..10).map(|_| room.enter().unwrap()).collect();
        assert!(matches!(room.enter(), Err(UseCaseError::Busy { .. })));
        reading.pop();
        assert!(room.enter().is_ok());
    }
}
