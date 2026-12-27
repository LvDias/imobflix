use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::ports::{
    AccessNumber, Broker, BrokerDirectory, CatalogueLimits, CatalogueReader, City, DeskDraft,
    DeskFilter, DeskOffer, DeskRow, FullAddress, MissingItem, Offer, OfferAccess, OfferAudience,
    OfferCaptor, OfferDesk, OfferFilter, OfferPage, OfferPlaces, OfferReader, OwnProperty,
    ReleasedAddress, SaveOffer,
};
use super::switches::{Creci, ListedAccount};

const PER_PAGE: usize = 12;

/// Every port, over what a test puts in it. The gate and the filters are of the real ones: here an offer is seen by
/// every reader whose captors have it, and one that is out is not in `offers`.
#[derive(Default)]
pub struct InMemoryCatalogue {
    pub brokers: Mutex<Vec<Broker>>,
    pub missing: Mutex<BTreeMap<Uuid, Vec<MissingItem>>>,
    pub account_epochs: Mutex<BTreeMap<Uuid, i64>>,
    /// By account and user. Without a line, the member has the id of the user.
    pub members: Mutex<BTreeMap<(Uuid, Uuid), Uuid>>,
    /// By account, and then by member.
    pub member_names: Mutex<BTreeMap<Uuid, BTreeMap<Uuid, String>>>,
    pub offers: Mutex<Vec<Offer>>,
    /// By offer, only of the ones to chosen accounts.
    pub audiences: Mutex<BTreeMap<Uuid, Vec<Uuid>>>,
    /// How many times the captors of a page were read.
    pub pages_of_captors: Mutex<u32>,
    /// By key, with the bytes of every width.
    pub photos: Mutex<BTreeMap<Uuid, Vec<u8>>>,
    pub addresses: Mutex<BTreeMap<Uuid, FullAddress>>,
    /// By offer and reader.
    pub accesses: Mutex<BTreeMap<(Uuid, Uuid), AccessNumber>>,
    /// By account.
    pub desk: Mutex<Vec<(Uuid, DeskDraft)>>,
    /// Who searched, and for how many.
    pub searches: Mutex<Vec<(Uuid, Creci)>>,
}

fn locked<T>(value: &Mutex<T>) -> Result<MutexGuard<'_, T>, UseCaseError> {
    value
        .lock()
        .map_err(|_| UseCaseError::Internal("catalogue lock poisoned".into()))
}

fn no_property() -> UseCaseError {
    UseCaseError::NotFound("property")
}

impl InMemoryCatalogue {
    fn seen(&self, reader: &CatalogueReader) -> Result<Vec<Offer>, UseCaseError> {
        let offers = locked(&self.offers)?;
        let audiences = locked(&self.audiences)?;
        let seen = offers.iter().filter(|offer| {
            let captor = offer.card.captor_workspace_id;
            let chosen = audiences.get(&offer.card.offer_id);
            let is_chosen = chosen.is_none_or(|readers| readers.contains(&reader.workspace_id()));
            reader.captors().contains(&captor) && (is_chosen || captor == reader.workspace_id())
        });
        Ok(seen.cloned().collect())
    }

    fn change<T>(
        &self,
        actor: &Actor,
        (property_id, version): (Uuid, i64),
        change: impl FnOnce(&mut DeskDraft) -> T,
    ) -> Result<T, UseCaseError> {
        let mut desk = locked(&self.desk)?;
        let mut found = desk.iter_mut();
        let found = found.find(|(workspace_id, draft)| {
            (*workspace_id, draft.row.property_id) == (actor.workspace_id(), property_id)
        });
        let (_, draft) = found.ok_or_else(no_property)?;
        if draft.row.version != version {
            return Err(UseCaseError::Conflict("offer".into()));
        }
        draft.row.version += 1;
        Ok(change(draft))
    }
}

#[async_trait]
impl BrokerDirectory for InMemoryCatalogue {
    async fn taking_part(&self, listed: &[ListedAccount]) -> Result<Vec<Broker>, UseCaseError> {
        let brokers = locked(&self.brokers)?;
        let is_listed = |broker: &&Broker| {
            listed.iter().any(|account| {
                account.workspace_id == broker.workspace_id && account.creci == broker.creci
            })
        };
        Ok(brokers.iter().filter(is_listed).cloned().collect())
    }

    async fn by_creci(
        &self,
        listed: &[ListedAccount],
        creci: &Creci,
    ) -> Result<Option<Broker>, UseCaseError> {
        let mut found = self.taking_part(listed).await?;
        found.retain(|broker| broker.creci == *creci);
        Ok(found.pop().filter(|_| found.is_empty()))
    }

    async fn member_of(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let members = locked(&self.members)?;
        let member_id = members.get(&(workspace_id, user_id)).copied();
        Ok(member_id.or(Some(user_id)))
    }

    async fn member_names(
        &self,
        workspace_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        let names = locked(&self.member_names)?;
        Ok(names.get(&workspace_id).cloned().unwrap_or_default())
    }

    async fn access_epochs(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, i64>, UseCaseError> {
        let epochs = locked(&self.account_epochs)?;
        let of_each = workspace_ids.iter();
        let of_each = of_each.map(|id| (*id, epochs.get(id).copied().unwrap_or_default()));
        Ok(of_each.collect())
    }

    async fn missing(&self, listed: &ListedAccount) -> Result<Vec<MissingItem>, UseCaseError> {
        let missing = locked(&self.missing)?;
        Ok(missing
            .get(&listed.workspace_id)
            .cloned()
            .unwrap_or_default())
    }
}

#[async_trait]
impl OfferReader for InMemoryCatalogue {
    async fn places(
        &self,
        reader: &CatalogueReader,
        city: Option<&City>,
    ) -> Result<OfferPlaces, UseCaseError> {
        let mut places = OfferPlaces::default();
        for Offer { card, .. } in self.seen(reader)? {
            let here = City {
                state: card.state,
                name: card.city,
            };
            if city == Some(&here) {
                if !places.categories.contains(&card.category) {
                    places.categories.push(card.category);
                }
                if !places.districts.contains(&card.district) {
                    places.districts.push(card.district);
                }
            }
            if !places.cities.contains(&here) {
                places.cities.push(here);
            }
        }
        Ok(places)
    }

    async fn page(
        &self,
        reader: &CatalogueReader,
        filter: &OfferFilter,
        page: u32,
    ) -> Result<OfferPage, UseCaseError> {
        let mut offers = self.seen(reader)?;
        offers.retain(|offer| {
            let card = &offer.card;
            card.captor_workspace_id != reader.workspace_id()
                && (&card.state, &card.city) == (&filter.city.state, &filter.city.name)
        });
        let first = page.saturating_sub(1) as usize * PER_PAGE;
        Ok(OfferPage {
            total: offers.len().min(120) as u32,
            has_more: offers.len() > 120,
            items: offers
                .into_iter()
                .skip(first)
                .take(PER_PAGE)
                .map(|offer| offer.card)
                .collect(),
        })
    }

    async fn offer(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<Offer>, UseCaseError> {
        let mut offers = self.seen(reader)?.into_iter();
        Ok(offers.find(|offer| offer.card.offer_id == offer_id))
    }

    async fn photo(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        catalogue_key: Uuid,
        width: u32,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        let offer = OfferReader::offer(self, reader, offer_id).await?;
        let has_it = offer.is_some_and(|offer| {
            offer.photos.iter().any(|photo| {
                photo.catalogue_key == catalogue_key
                    && photo.sizes.iter().any(|size| size.width == width)
            })
        });
        let photos = locked(&self.photos)?;
        Ok(photos.get(&catalogue_key).filter(|_| has_it).cloned())
    }

    async fn captor_of(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<OfferCaptor>, UseCaseError> {
        let offer = OfferReader::offer(self, reader, offer_id).await?;
        Ok(offer.map(|offer| OfferCaptor {
            workspace_id: offer.card.captor_workspace_id,
            code_number: offer.card.code_number,
            is_reserved: offer.card.is_reserved,
        }))
    }

    async fn captors_of(
        &self,
        reader: &CatalogueReader,
        offer_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, OfferCaptor>, UseCaseError> {
        *locked(&self.pages_of_captors)? += 1;
        let mut captors = BTreeMap::new();
        for id in offer_ids {
            if let Some(captor) = self.captor_of(reader, *id).await? {
                captors.insert(*id, captor);
            }
        }
        Ok(captors)
    }
}

#[async_trait]
impl ReleasedAddress for InMemoryCatalogue {
    async fn read(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        _asked_on: Date,
        reader_epoch: i64,
    ) -> Result<Option<FullAddress>, UseCaseError> {
        let offer = OfferReader::offer(self, reader, offer_id).await?;
        let access = locked(&self.accesses)?
            .get(&(offer_id, reader.workspace_id()))
            .copied();
        let is_current =
            access.is_some_and(|now| now.epoch == reader_epoch && now.had_authorization);
        let addresses = locked(&self.addresses)?;
        Ok(addresses
            .get(&offer_id)
            .filter(|_| offer.is_some() && is_current)
            .cloned())
    }
}

#[async_trait]
impl OfferDesk for InMemoryCatalogue {
    async fn list(
        &self,
        actor: &Actor,
        filter: &DeskFilter,
        page: PageRequest,
    ) -> Result<(Vec<DeskRow>, u64), UseCaseError> {
        let desk = locked(&self.desk)?;
        let own = desk
            .iter()
            .filter(|(workspace_id, _)| *workspace_id == actor.workspace_id());
        let rows = own.map(|(_, draft)| draft.row.clone());
        let rows: Vec<_> = rows
            .filter(|row| row.offer.is_some() == filter.is_offered)
            .collect();
        let total = rows.len() as u64;
        let rows = rows.into_iter().skip(page.offset() as usize);
        Ok((rows.take(page.limit() as usize).collect(), total))
    }

    async fn draft(&self, actor: &Actor, property_id: Uuid) -> Result<DeskDraft, UseCaseError> {
        let desk = locked(&self.desk)?;
        let mut drafts = desk.iter();
        let found = drafts.find(|(workspace_id, draft)| {
            (*workspace_id, draft.row.property_id) == (actor.workspace_id(), property_id)
        });
        found
            .map(|(_, draft)| draft.clone())
            .ok_or_else(no_property)
    }

    async fn properties_of_codes(
        &self,
        actor: &Actor,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError> {
        let desk = locked(&self.desk)?;
        let own = desk.iter().filter(|(workspace_id, draft)| {
            *workspace_id == actor.workspace_id() && code_numbers.contains(&draft.row.code_number)
        });
        let own = own.map(|(_, draft)| OwnProperty {
            property_id: draft.row.property_id,
            code_number: draft.row.code_number,
            title: draft.row.title.clone(),
        });
        Ok(own.collect())
    }

    async fn to_confirm(&self, actor: &Actor) -> Result<u32, UseCaseError> {
        let desk = locked(&self.desk)?;
        let waiting = desk.iter().filter(|(workspace_id, draft)| {
            let offer = draft.row.offer.as_ref();
            *workspace_id == actor.workspace_id()
                && offer.is_some_and(|offer| offer.restored_from.is_some())
        });
        Ok(waiting.count() as u32)
    }

    async fn save(&self, actor: &Actor, offer: SaveOffer) -> Result<DeskRow, UseCaseError> {
        self.change(actor, (offer.property_id, offer.version), |draft| {
            draft.title = offer.title;
            draft.description = offer.description;
            draft.row.is_on_site = offer.is_on_site;
            let offer_id = draft.row.offer.as_ref().map(|offer| offer.offer_id);
            draft.row.offer = offer.audience.map(|audience| DeskOffer {
                offer_id: offer_id.unwrap_or_else(Uuid::now_v7),
                audience,
                restored_from: None,
            });
            draft.row.clone()
        })
    }

    async fn take_out(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<DeskRow, UseCaseError> {
        self.change(actor, (property_id, version), |draft| {
            draft.row.offer = None;
            draft.row.clone()
        })
    }

    async fn confirm_everyone(
        &self,
        actor: &Actor,
        offers: &[(Uuid, i64)],
    ) -> Result<Vec<DeskRow>, UseCaseError> {
        let confirm = |draft: &mut DeskDraft| {
            if let Some(offer) = &mut draft.row.offer {
                offer.restored_from = None;
            }
            draft.row.clone()
        };
        let confirmed = offers.iter();
        let confirmed = confirmed.map(|offer| self.change(actor, *offer, confirm));
        confirmed.collect()
    }

    async fn confirm_chosen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
        readers: &[Uuid],
    ) -> Result<DeskRow, UseCaseError> {
        self.change(actor, (property_id, version), |draft| {
            if let Some(offer) = &mut draft.row.offer {
                offer.audience = OfferAudience::Chosen(readers.to_vec());
                offer.restored_from = None;
            }
            draft.row.clone()
        })
    }
}

#[async_trait]
impl OfferAccess for InMemoryCatalogue {
    async fn open(&self, reader: &CatalogueReader, offer_id: Uuid) -> Result<i64, UseCaseError> {
        let mut accesses = locked(&self.accesses)?;
        let line = accesses.entry((offer_id, reader.workspace_id()));
        let new = AccessNumber {
            epoch: 0,
            cause: None,
            had_authorization: true,
        };
        Ok(line.or_insert(new).epoch)
    }

    async fn current(
        &self,
        offer_id: Uuid,
        reader_workspace_id: Uuid,
        _asked_on: Date,
    ) -> Result<Option<AccessNumber>, UseCaseError> {
        let accesses = locked(&self.accesses)?;
        Ok(accesses.get(&(offer_id, reader_workspace_id)).copied())
    }
}

/// It refuses nothing and says who asked.
#[async_trait]
impl CatalogueLimits for InMemoryCatalogue {
    async fn page_of_list(&self, _user_id: Uuid) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn creci_search(&self, workspace_id: Uuid, crecis: &[Creci]) -> Result<(), UseCaseError> {
        let mut searches = locked(&self.searches)?;
        for creci in crecis {
            let search = (workspace_id, creci.clone());
            if !searches.contains(&search) {
                searches.push(search);
            }
        }
        Ok(())
    }
}
