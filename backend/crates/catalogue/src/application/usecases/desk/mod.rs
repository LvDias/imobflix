use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::door::{ACT, CatalogueDoor, Entered, LOOK, not_found};
use crate::application::ports::{
    Broker, CRECIS_PER_DAY, CatalogueLimits, DeskDraft, DeskFilter, DeskRow, OfferAudience,
    OfferDesk, SaveOffer,
};
use crate::application::switches::Creci;

const MAX_READERS: usize = 30;
const MAX_OFFERS: usize = 200;
/// The number is `CRECIS_PER_DAY`.
const TOO_MANY_NEW: &str = "Você pode adicionar até 20 corretores novos por dia. Salve com menos e adicione os outros amanhã.";

/// As the person typed it.
pub struct TypedCreci {
    pub state: String,
    pub number: String,
}

pub enum AskedAudience {
    Nobody,
    Everyone,
    Chosen(Vec<TypedCreci>),
}

pub struct SaveOfferRequest {
    /// Its audience is the one of `audience`, when the accounts are found.
    pub offer: SaveOffer,
    pub audience: AskedAudience,
}

pub struct ShownDraft {
    pub draft: DeskDraft,
    pub readers: Vec<Broker>,
    /// Chosen ones who do not take part now.
    pub absent_readers: u32,
}

/// The side of the captor. Each method takes what was sent as a function, read only after the door: outside it, a
/// request that is wrong gets the same answer as one that is right.
#[derive(Clone)]
pub struct CatalogueDesk {
    pub door: CatalogueDoor,
    pub desk: Arc<dyn OfferDesk>,
    pub limits: Arc<dyn CatalogueLimits>,
}

impl CatalogueDesk {
    pub async fn list(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<(DeskFilter, PageRequest), UseCaseError>,
    ) -> Result<(Vec<DeskRow>, u64, PageRequest), UseCaseError> {
        self.door.enter(actor, LOOK).await?;
        let (filter, page) = request()?;
        let (rows, total) = self.desk.list(actor, &filter, page).await?;
        Ok((rows, total, page))
    }

    pub async fn draft(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<ShownDraft, UseCaseError> {
        let entered = self.door.enter(actor, LOOK).await?;
        let draft = self.desk.draft(actor, property_id).await?;
        let chosen = chosen(&draft);
        let mut readers = entered.brokers;
        readers.retain(|broker| chosen.contains(&broker.workspace_id));
        Ok(ShownDraft {
            absent_readers: (chosen.len() - readers.len()) as u32,
            draft,
            readers,
        })
    }

    pub async fn save(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<SaveOfferRequest, UseCaseError>,
    ) -> Result<DeskRow, UseCaseError> {
        let entered = self.enter_to_change(actor).await?;
        let SaveOfferRequest {
            mut offer,
            audience,
        } = request()?;
        offer.audience = match audience {
            AskedAudience::Nobody if !offer.is_on_site => {
                let message = "Escolha pelo menos um lugar.";
                return Err(UseCaseError::validation("is_in_catalogue", message));
            }
            AskedAudience::Nobody => None,
            AskedAudience::Everyone => Some(OfferAudience::Everyone),
            AskedAudience::Chosen(typed) => {
                let readers = self.readers(actor, &entered, offer.property_id, &typed);
                Some(OfferAudience::Chosen(readers.await?))
            }
        };
        self.desk.save(actor, offer).await
    }

    pub async fn take_out(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<(Uuid, i64), UseCaseError>,
    ) -> Result<DeskRow, UseCaseError> {
        self.enter_to_change(actor).await?;
        let (property_id, version) = request()?;
        self.desk.take_out(actor, property_id, version).await
    }

    pub async fn confirm_everyone(
        &self,
        actor: &Actor,
        offers: impl FnOnce() -> Result<Vec<(Uuid, i64)>, UseCaseError>,
    ) -> Result<Vec<DeskRow>, UseCaseError> {
        self.enter_to_change(actor).await?;
        let offers = offers()?;
        if !(1..=MAX_OFFERS).contains(&offers.len()) {
            let message = "Confirme de 1 a 200 imóveis.";
            return Err(UseCaseError::validation("offers", message));
        }
        self.desk.confirm_everyone(actor, &offers).await
    }

    pub async fn confirm_chosen(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<(Uuid, i64, Vec<TypedCreci>), UseCaseError>,
    ) -> Result<DeskRow, UseCaseError> {
        let entered = self.enter_to_change(actor).await?;
        let (property_id, version, typed) = request()?;
        let readers = self.readers(actor, &entered, property_id, &typed).await?;
        let confirmed = self
            .desk
            .confirm_chosen(actor, property_id, version, &readers);
        confirmed.await
    }

    /// Criterion 13: one that does not exist, that does not take part and that is of two accounts get one answer.
    pub async fn search(
        &self,
        actor: &Actor,
        request: impl FnOnce() -> Result<TypedCreci, UseCaseError>,
    ) -> Result<Broker, UseCaseError> {
        let entered = self.enter_to_change(actor).await?;
        let creci = parsed(&request()?, "number")?;
        refuse_own(&entered, &creci, "number")?;
        let account = entered.reader.workspace_id();
        self.limits
            .creci_search(account, std::slice::from_ref(&creci))
            .await?;
        let found = with_creci(&entered, &creci);
        found.cloned().ok_or_else(not_found)
    }

    async fn enter_to_change(&self, actor: &Actor) -> Result<Entered, UseCaseError> {
        actor.require_change()?;
        self.door.enter(actor, ACT).await
    }

    /// Each CRECI that is not in "Quem vê" yet counts as a search, also one that is of nobody: without it, saving would
    /// be a search without a number. One that was searched today does not count again.
    async fn readers(
        &self,
        actor: &Actor,
        entered: &Entered,
        property_id: Uuid,
        typed: &[TypedCreci],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let draft = self.desk.draft(actor, property_id).await?;
        let refused = |message: &str| Err(UseCaseError::validation("readers", message));
        if typed.is_empty() {
            return refused("Adicione pelo menos um corretor.");
        }
        if typed.len() > MAX_READERS {
            return refused("Escolha até 30 corretores.");
        }
        let mut crecis = BTreeSet::new();
        for one in typed {
            let creci = parsed(one, "readers")?;
            refuse_own(entered, &creci, "readers")?;
            crecis.insert(creci);
        }
        let chosen = chosen(&draft);
        let found = crecis.iter().map(|creci| with_creci(entered, creci));
        let found: Vec<Option<Uuid>> = found
            .map(|broker| broker.map(|broker| broker.workspace_id))
            .collect();
        let is_new = |id: &Option<Uuid>| id.is_none_or(|id| !chosen.contains(&id));
        let new = crecis.iter().zip(&found).filter(|&(_, id)| is_new(id));
        let new: Vec<Creci> = new.map(|(creci, _)| creci.clone()).collect();
        if new.len() > CRECIS_PER_DAY {
            return refused(TOO_MANY_NEW);
        }
        if !new.is_empty() {
            let account = entered.reader.workspace_id();
            self.limits.creci_search(account, &new).await?;
        }
        match found.into_iter().collect::<Option<Vec<Uuid>>>() {
            Some(readers) => Ok(readers),
            None => refused("Não encontramos um destes CRECIs no catálogo. Confira com a pessoa."),
        }
    }
}

fn chosen(draft: &DeskDraft) -> &[Uuid] {
    match draft.row.offer.as_ref().map(|offer| &offer.audience) {
        Some(OfferAudience::Chosen(readers)) => readers,
        _ => &[],
    }
}

fn parsed(typed: &TypedCreci, field: &str) -> Result<Creci, UseCaseError> {
    Creci::new(&typed.state, &typed.number).ok_or_else(|| {
        UseCaseError::validation(field, "Confira o estado e o número inteiro do CRECI.")
    })
}

fn refuse_own(entered: &Entered, creci: &Creci, field: &str) -> Result<(), UseCaseError> {
    let own = entered.reader.workspace_id();
    let mut brokers = entered.brokers.iter();
    if brokers.any(|broker| broker.workspace_id == own && broker.creci == *creci) {
        return Err(UseCaseError::validation(field, "Este é o seu CRECI."));
    }
    Ok(())
}

/// Among the ones who take part now, and only when it is of one of them.
fn with_creci<'a>(entered: &'a Entered, creci: &Creci) -> Option<&'a Broker> {
    let mut found = entered
        .brokers
        .iter()
        .filter(|broker| broker.creci == *creci);
    let first = found.next();
    first.filter(|_| found.next().is_none())
}
