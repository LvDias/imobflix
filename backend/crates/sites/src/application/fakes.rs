use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{
    Actor, Channel, ClientIp, Encryption, OpenedFile, PageRequest, UseCaseError, clock,
};
use time::OffsetDateTime;
use time::macros::datetime;
use uuid::Uuid;

use super::door::{SiteAccounts, SiteSwitches};
use super::ports::{
    AreaUnit, Broker, BrokerCreci, BrokerDirectory, Category, FormSettings, Highlights, ImageSize,
    KeyedPhoto, ListingAddress, ListingCard, ListingCounts, ListingDesk, ListingDraft,
    ListingFacets, ListingFilter, ListingPage, ListingRow, ListingRowFilter, PortraitPreparer,
    PreparedImage, Purpose, RentTerms, SaleTerms, SaveFormSettings, SaveListing, ShownCounts,
    ShownForm, ShownPhoto, SiteForm, SiteLead, SiteListing, SiteListings, SitePhoto,
};
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::{SiteAddress, WhatsApp};

pub const PUBLISHED: OffsetDateTime = datetime!(2026-12-26 12:00 UTC);

pub fn encryption() -> Encryption {
    Encryption::from_hex(&"5e".repeat(32)).unwrap()
}

pub fn actor_with(workspace_id: Uuid, permissions: &[&str]) -> Actor {
    let permissions = permissions.iter().map(|one| one.to_string()).collect();
    Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Web)
}

pub fn owner(workspace_id: Uuid) -> Actor {
    actor_with(workspace_id, &["workspace:write"])
}

pub fn switches(accounts: &[Uuid]) -> SiteSwitches {
    SiteSwitches {
        is_enabled: true,
        accounts: SiteAccounts::Only(accounts.iter().copied().collect()),
        is_indexed: true,
    }
}

pub fn address(text: &str) -> SiteAddress {
    SiteAddress::parse(text).unwrap()
}

/// On, with an address and a number.
pub fn open_site(workspace_id: Uuid, name: &str) -> Site {
    let site = Site::not_saved(workspace_id, Uuid::now_v7(), clock::now());
    Site {
        version: 1,
        is_on: true,
        address: Some(address(name)),
        whatsapp: Some(WhatsApp::parse("62900000000").unwrap()),
        turned_on_at: Some(site.created_at),
        ..site
    }
}

pub fn broker() -> Broker {
    Broker {
        user_id: Uuid::now_v7(),
        professional_name: Some("Ana Exemplo".into()),
        creci: Some(BrokerCreci {
            number: "00000".into(),
            state: "GO".into(),
            is_company: false,
        }),
        presentation: Some("Apresentação inventada".into()),
        cities: vec!["Goiânia".into()],
        neighborhoods: vec!["Setor Exemplo".into()],
        specialties: vec!["Apartamentos".into()],
        languages: vec!["Português".into()],
        photo_key: Some("photos/first.jpg".into()),
        missing: Vec::new(),
    }
}

pub fn photo() -> SitePhoto {
    SitePhoto {
        public_key: Uuid::new_v4(),
        caption: None,
        sizes: vec![ImageSize {
            width: 320,
            height: 240,
        }],
    }
}

pub fn sale() -> Option<SaleTerms> {
    Some(SaleTerms {
        price_cents: 65_000_000,
        accepts_financing: true,
        accepts_exchange: false,
    })
}

pub fn rent() -> Option<RentTerms> {
    Some(RentTerms {
        rent_cents: 250_000,
        guarantees: Vec::new(),
        available_from: None,
    })
}

pub fn listing(code_number: i32, sale: Option<SaleTerms>, rent: Option<RentTerms>) -> SiteListing {
    let cover = photo();
    SiteListing {
        card: ListingCard {
            property_id: Uuid::now_v7(),
            code_number,
            title: "Casa, Setor Exemplo".into(),
            category: Category::House,
            state: "GO".into(),
            city: "Goiânia".into(),
            district: "Setor Exemplo".into(),
            is_reserved: false,
            sale,
            rent,
            private_area: Some(Decimal::new(8250, 2)),
            total_area: None,
            area_unit: AreaUnit::SquareMeter,
            bedrooms: Some(3),
            suites: None,
            bathrooms: None,
            parking_spaces: None,
            cover: cover.clone(),
        },
        description: None,
        condominium_fee_cents: None,
        property_tax: None,
        rooms: None,
        floors: None,
        built_in: None,
        furnished: None,
        private_bathroom: None,
        photos: vec![cover],
        published_at: PUBLISHED,
        changed_at: PUBLISHED,
    }
}

/// Every port, with what a test puts in it.
#[derive(Default)]
pub struct World {
    pub brokers: Mutex<HashMap<Uuid, Broker>>,
    pub profile_photo: Mutex<Option<Vec<u8>>>,
    pub listings: Mutex<Vec<(Uuid, SiteListing)>>,
    /// Of the properties that left the site.
    pub held_photos: Mutex<Vec<(Uuid, KeyedPhoto)>>,
    pub asked: Mutex<Vec<(ListingFilter, PageRequest)>>,
    pub forms: Mutex<HashMap<Uuid, FormSettings>>,
    pub leads: Mutex<Vec<(Uuid, SiteLead, ClientIp)>>,
    pub desk_calls: Mutex<Vec<&'static str>>,
    pub queries: Mutex<Vec<&'static str>>,
}

impl World {
    pub fn with(accounts: &[Uuid]) -> Arc<Self> {
        let world = Self::default();
        *world.profile_photo.lock().unwrap() = Some(vec![9; 400]);
        for account in accounts {
            world.brokers.lock().unwrap().insert(*account, broker());
        }
        Arc::new(world)
    }

    pub fn change_broker(&self, account: Uuid, change: impl FnOnce(&mut Broker)) {
        change(self.brokers.lock().unwrap().get_mut(&account).unwrap());
    }

    pub fn put_form(&self, account: Uuid, is_active: bool) {
        let form = FormSettings {
            version: 1,
            is_active,
            consent_text: Some("Autorizo o contato.".into()),
            consent_version: Some(1),
            notice: None,
            policy_url: None,
        };
        self.forms.lock().unwrap().insert(account, form);
    }

    pub fn put_listing(&self, account: Uuid, listing: SiteListing) -> Uuid {
        let key = listing.card.cover.public_key;
        self.listings.lock().unwrap().push((account, listing));
        key
    }

    fn of(&self, account: Uuid) -> Vec<SiteListing> {
        let listings = self.listings.lock().unwrap();
        let own = listings.iter().filter(|(one, _)| *one == account);
        own.map(|(_, listing)| listing.clone()).collect()
    }

    fn cards(&self, account: Uuid) -> Vec<ListingCard> {
        let listings = self.of(account).into_iter();
        listings.map(|listing| listing.card).collect()
    }

    fn asked(&self, query: &'static str) {
        self.queries.lock().unwrap().push(query);
    }

    fn called(&self, call: &'static str) {
        self.desk_calls.lock().unwrap().push(call);
    }
}

#[async_trait]
impl BrokerDirectory for World {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Broker>, UseCaseError> {
        self.asked("broker");
        Ok(self.brokers.lock().unwrap().get(&workspace_id).cloned())
    }

    async fn photo(&self, _workspace_id: Uuid) -> Result<Option<Vec<u8>>, UseCaseError> {
        Ok(self.profile_photo.lock().unwrap().clone())
    }
}

#[async_trait]
impl PortraitPreparer for World {
    /// The length of the photo is its width, and what comes back is not what was sent.
    async fn prepare(
        &self,
        photo: Vec<u8>,
        widths: &[u32],
    ) -> Result<Vec<PreparedImage>, UseCaseError> {
        let own = u32::try_from(photo.len()).unwrap();
        let image = |width: &u32| {
            let width = own.min(*width);
            PreparedImage {
                size: ImageSize {
                    width,
                    height: width,
                },
                bytes: format!("webp {width}").into_bytes(),
            }
        };
        Ok(widths.iter().map(image).collect())
    }
}

#[async_trait]
impl SiteListings for World {
    async fn counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError> {
        let cards = self.cards(workspace_id);
        let of = |purpose, is_open: fn(&ListingCard) -> bool| {
            let count = cards.iter().filter(|card| is_open(card)).count() as u64;
            (count > 0).then_some((purpose, count))
        };
        let sale = of(Purpose::Sale, |card| card.sale.is_some());
        let rent = of(Purpose::Rent, |card| card.rent.is_some());
        Ok(ShownCounts {
            total: cards.len() as u64,
            purposes: sale.into_iter().chain(rent).collect(),
        })
    }

    async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<ListingPage, UseCaseError> {
        self.asked.lock().unwrap().push((filter.clone(), page));
        let items = self.cards(workspace_id);
        Ok(ListingPage {
            total: items.len() as u64,
            items,
            facets: ListingFacets::default(),
        })
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        code_number: i32,
    ) -> Result<Option<SiteListing>, UseCaseError> {
        let mut own = self.of(workspace_id).into_iter();
        Ok(own.find(|listing| listing.card.code_number == code_number))
    }

    async fn similar(
        &self,
        workspace_id: Uuid,
        code_number: i32,
        limit: u32,
    ) -> Result<Vec<ListingCard>, UseCaseError> {
        let others = self.cards(workspace_id).into_iter();
        let others = others.filter(|card| card.code_number != code_number);
        Ok(others.take(limit as usize).collect())
    }

    async fn highlights(&self, workspace_id: Uuid) -> Result<Highlights, UseCaseError> {
        Ok(Highlights {
            are_chosen: false,
            items: self.cards(workspace_id),
        })
    }

    async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError> {
        let own = self.of(workspace_id).into_iter();
        let addresses = own.map(|listing| ListingAddress {
            code_number: listing.card.code_number,
            title: listing.card.title,
            changed_at: listing.changed_at,
        });
        Ok(addresses.collect())
    }

    async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError> {
        let shown = self.of(workspace_id).into_iter().flat_map(|listing| {
            let photos = listing.photos.into_iter();
            photos.map(move |photo| KeyedPhoto {
                public_key: photo.public_key,
                code_number: listing.card.code_number,
                shown: Some(ShownPhoto {
                    title: listing.card.title.clone(),
                    photo,
                }),
            })
        });
        let held = self.held_photos.lock().unwrap();
        let held = held.iter().filter(|(account, _)| *account == workspace_id);
        let all = shown.chain(held.map(|(_, photo)| photo.clone()));
        Ok(all
            .filter(|photo| public_keys.contains(&photo.public_key))
            .collect())
    }

    async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.asked("photo");
        let listings = self.listings.lock().unwrap();
        let mut found = listings.iter();
        let found = found.find(|(_, listing)| listing.card.cover.public_key == public_key);
        Ok(found.map(|(account, _)| *account))
    }

    async fn photo(
        &self,
        public_key: Uuid,
        width: u32,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        let account = self.account_of_photo(public_key).await?;
        Ok(account
            .filter(|_| width == 320)
            .map(|_| b"photo".to_vec().into()))
    }
}

#[async_trait]
impl ListingDesk for World {
    async fn counts(&self, _actor: &Actor) -> Result<ListingCounts, UseCaseError> {
        Ok(ListingCounts {
            chosen: 3,
            shown: 2,
            shown_for_sale: 2,
            shown_for_rent: 1,
            with_hold: 1,
            waiting_check: 0,
        })
    }

    async fn list(
        &self,
        _actor: &Actor,
        filter: &ListingRowFilter,
        _page: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError> {
        self.called(match filter {
            ListingRowFilter {
                is_chosen: true,
                only_ready: false,
                has_hold: false,
                search: None,
            } => "list chosen",
            _ => "list filtered",
        });
        Ok((Vec::new(), 0))
    }

    async fn draft(&self, _: &Actor, _: Uuid) -> Result<ListingDraft, UseCaseError> {
        self.called("draft");
        Err(UseCaseError::NotFound("property"))
    }

    async fn save(&self, _: &Actor, _: SaveListing) -> Result<ListingRow, UseCaseError> {
        self.called("save");
        Err(UseCaseError::NotFound("property"))
    }

    async fn take_off(&self, _: &Actor, _: Uuid, _: i64) -> Result<ListingRow, UseCaseError> {
        self.called("take_off");
        Err(UseCaseError::NotFound("property"))
    }

    async fn highlight(&self, _: &Actor, _: &[Uuid]) -> Result<(), UseCaseError> {
        self.called("highlight");
        Ok(())
    }
}

#[async_trait]
impl SiteForm for World {
    async fn shown(&self, workspace_id: Uuid) -> Result<Option<ShownForm>, UseCaseError> {
        self.asked("form");
        let forms = self.forms.lock().unwrap();
        let form = forms.get(&workspace_id).filter(|form| form.is_active);
        Ok(form.map(|form| ShownForm {
            consent_text: form.consent_text.clone().unwrap(),
            consent_version: form.consent_version.unwrap(),
            notice: form.notice.clone(),
            policy_url: None,
            policy_name: None,
        }))
    }

    async fn receive(
        &self,
        workspace_id: Uuid,
        lead: SiteLead,
        client: ClientIp,
    ) -> Result<(), UseCaseError> {
        self.leads
            .lock()
            .unwrap()
            .push((workspace_id, lead, client));
        Ok(())
    }

    async fn settings(&self, actor: &Actor) -> Result<FormSettings, UseCaseError> {
        let forms = self.forms.lock().unwrap();
        let form = forms.get(&actor.workspace_id()).cloned();
        Ok(form.unwrap_or(FormSettings {
            version: 0,
            is_active: false,
            consent_text: None,
            consent_version: None,
            notice: None,
            policy_url: None,
        }))
    }

    async fn save(
        &self,
        actor: &Actor,
        settings: SaveFormSettings,
    ) -> Result<FormSettings, UseCaseError> {
        let account = actor.workspace_id();
        self.put_form(account, settings.is_active);
        let text = Some(settings.consent_text);
        self.forms
            .lock()
            .unwrap()
            .get_mut(&account)
            .unwrap()
            .consent_text = text;
        SiteForm::settings(self, actor).await
    }
}
