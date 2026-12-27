use std::collections::HashSet;

use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{ListingRowView, SiteListingDesk, allow};
use crate::application::audit::site_listing_event;
use crate::application::repositories::traits::{ChosenPhoto, SiteListingChange};
use crate::application::usecases::property::PropertyDesk;
use crate::enterprise::value_objects::{CAPTION, Finding, OwnAddress, findings, text};

const DESCRIPTION: usize = 5000;

pub struct SaveSiteListingRequest {
    pub property_id: Uuid,
    pub version: i64,
    /// The one of the draft that the person read.
    pub source_hash: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub photos: Vec<ChosenPhoto>,
    /// The person said that there is no name, phone or address of the owner.
    pub is_checked: bool,
    /// The person read what was found, and it is right as it is.
    pub accepts_findings: bool,
    pub seen_photo_ids: Vec<Uuid>,
    pub keeps_new_photos: bool,
}

pub struct SaveSiteListingUseCase {
    desk: SiteListingDesk,
}

impl SaveSiteListingUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SaveSiteListingRequest,
    ) -> Result<ListingRowView, UseCaseError> {
        allow(actor)?;
        actor.require_change()?;
        let property_id = request.property_id;
        let accepts_findings = request.accepts_findings;
        let desk = &self.desk.property_desk;
        let change = check_copy(desk, actor, request).await?;
        let writer = desk.writer(actor, property_id).await?;
        let action = match change.version {
            0 => AuditAction::Created,
            _ => AuditAction::Updated,
        };
        let changes = AuditChanges::new()
            .value("is_chosen", true)
            .value("photos", change.photos.len())
            .value("accepts_findings", accepts_findings);
        let audit = site_listing_event(actor, action, property_id, changes)?;
        self.desk
            .site_listing_repository
            .save(&writer, change, audit)
            .await?;
        self.desk.row(actor, property_id).await
    }
}

/// What the copy asks of its texts and photos, for the site and for the catalogue.
pub(in crate::application::usecases) async fn check_copy(
    desk: &PropertyDesk,
    actor: &Actor,
    request: SaveSiteListingRequest,
) -> Result<SiteListingChange, UseCaseError> {
    let property = desk.find(actor, request.property_id).await?.property;
    let title = text::line("title", request.title, text::TITLE)?;
    let description = text::paragraph("description", request.description, DESCRIPTION)?;
    let photos = checked_photos(request.photos)?;
    if !request.is_checked {
        return Err(UseCaseError::validation(
            "is_checked",
            "Marque que você conferiu.",
        ));
    }
    if !request.accepts_findings {
        let captions = photos.iter().filter_map(|photo| photo.caption.as_deref());
        let texts = title.as_deref().into_iter().chain(description.as_deref());
        let data = property.data();
        let own = OwnAddress {
            street: data.street.as_deref(),
            street_number: data.number.as_deref(),
            zip_code: data.zip_code.as_deref(),
            condominium: data.condominium_name.as_deref(),
            block: data.block.as_deref(),
            unit: data.unit.as_deref(),
        };
        refuse_findings(texts.chain(captions), own)?;
    }
    Ok(SiteListingChange {
        property_id: request.property_id,
        version: request.version,
        source_hash: request.source_hash,
        title,
        description,
        photos,
        seen_photo_ids: request.seen_photo_ids,
        keeps_new_photos: request.keeps_new_photos,
        member_id: desk.member_id(actor).await?,
    })
}

fn checked_photos(photos: Vec<ChosenPhoto>) -> Result<Vec<ChosenPhoto>, UseCaseError> {
    let mut seen = HashSet::new();
    if !photos.iter().all(|photo| seen.insert(photo.photo_id)) {
        return Err(UseCaseError::validation(
            "photos",
            "A mesma foto veio duas vezes.",
        ));
    }
    photos
        .into_iter()
        .map(|photo| {
            Ok(ChosenPhoto {
                caption: text::line("photos", photo.caption, CAPTION)?,
                ..photo
            })
        })
        .collect()
}

/// Each text by itself: the end of one and the beginning of the next are not a number. The message has every piece
/// found, for the person to look at before accepting.
fn refuse_findings<'a>(
    texts: impl Iterator<Item = &'a str>,
    own: OwnAddress<'_>,
) -> Result<(), UseCaseError> {
    let mut found: Vec<(Finding, Vec<String>)> = Vec::new();
    for (finding, piece) in texts.flat_map(|text| findings(text, own)) {
        let piece = format!("“{piece}”");
        match found.iter_mut().find(|(known, _)| *known == finding) {
            Some((_, pieces)) if pieces.contains(&piece) => {}
            Some((_, pieces)) => pieces.push(piece),
            None => found.push((finding, vec![piece])),
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let found = found.iter();
    let found: Vec<String> = found
        .map(|(finding, pieces)| format!("{} {}", finding.label(), pieces.join(", ")))
        .collect();
    Err(UseCaseError::validation(
        "accepts_findings",
        &format!(
            "Os textos parecem ter: {}. Confira antes de salvar.",
            found.join("; ")
        ),
    ))
}
