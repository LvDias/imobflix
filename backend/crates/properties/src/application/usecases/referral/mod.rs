pub mod get;
pub mod list_properties;
pub mod remove;
pub mod save;
pub mod set_validity;

use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::owner::READ_CUSTOMERS;
use super::property::{PropertyDesk, WRITE};
use crate::application::audit::{ReferralAudit, property_event, referral_changes};
use crate::application::ports::{OwnerContact, OwnerDirectory};
use crate::application::repositories::traits::{
    ReferralChange, ReferralReason, ReferralRepository, ReferralUpdate, StoredReferral,
};
use crate::application::scope::{Scope, Writer};
use crate::enterprise::entities::Property;

const HIDDEN: &str = "A indicação deste imóvel já foi registrada e você não pode mudar. Fale com o titular ou um administrador da conta.";

pub(super) enum Referrer {
    Seen(OwnerContact),
    Erased,
    /// With a broker. Only who manages the agency reads that.
    Left,
    Hidden,
}

#[derive(Clone)]
pub struct ReferralDesk {
    pub property_desk: PropertyDesk,
    pub referral_repository: Arc<dyn ReferralRepository>,
    pub owner_directory: Arc<dyn OwnerDirectory>,
}

impl ReferralDesk {
    /// The caller already found the property.
    async fn read(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<Option<(StoredReferral, Referrer)>, UseCaseError> {
        let repository = &self.referral_repository;
        let found = repository.find(actor.workspace_id(), property_id).await?;
        let Some(referral) = found else {
            return Ok(None);
        };
        let Some(id) = referral.referrer_id else {
            return Ok(Some((referral, Referrer::Erased)));
        };
        let referrer = match self.owner_directory.list(actor, &[id]).await?.pop() {
            Some(contact) => Referrer::Seen(contact),
            None if actor.agency_member_id().is_none() || Scope::from(actor).manages() => {
                Referrer::Left
            }
            None => Referrer::Hidden,
        };
        Ok(Some((referral, referrer)))
    }

    /// The property, for who may change its owners, and the referral, once the version on the screen is the last one.
    async fn open(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: Option<i64>,
    ) -> Result<(Property, Option<StoredReferral>), UseCaseError> {
        actor.require(WRITE)?;
        actor.require(READ_CUSTOMERS)?;

        let property = self.property_desk.find_to_write(actor, property_id).await?;
        let property = property.property;
        if !Scope::from(actor).can_change_owners(property.record()) {
            return Err(UseCaseError::Forbidden);
        }
        let current = match self.read(actor, property_id).await? {
            Some((_, Referrer::Hidden)) => return Err(UseCaseError::Refused(HIDDEN.into())),
            found => found.map(|(referral, _)| referral),
        };
        if current.as_ref().map(|referral| referral.version) != version {
            return Err(UseCaseError::Conflict("referral".into()));
        }
        Ok((property, current))
    }

    async fn save(
        &self,
        actor: &Actor,
        property: &Property,
        version: Option<i64>,
        (change, reason, audit): (ReferralChange, Option<ReferralReason>, ReferralAudit),
    ) -> Result<(), UseCaseError> {
        let audit: OutboxEvent = property_event(
            actor,
            AuditAction::Updated,
            property,
            referral_changes(audit),
        )?;
        let update = ReferralUpdate {
            writer: &Writer::of(actor, property.record()),
            member_id: self.property_desk.member_id(actor).await?,
            property_id: property.record().id,
            version,
            change,
            reason,
            audit,
        };
        self.referral_repository.save(update).await
    }
}
