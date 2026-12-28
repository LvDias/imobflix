use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use super::{
    CatalogueDeskDto, CatalogueDeskImageDto, CatalogueDeskPhotoDto, CatalogueDeskQuery,
    CatalogueDeskRowDto, SaveCatalogueOfferBody,
};
use crate::application::ports::{
    ChosenPhoto, DeskFilter, DeskImage, DeskRow, OfferAudience, SaveOffer,
};
use crate::application::usecases::desk::{AskedAudience, SaveOfferRequest, ShownDraft, TypedCreci};
use crate::infra::http::options::CatalogueAudienceDto;
use crate::infra::http::people::CatalogueCreciBody;

impl From<DeskImage> for CatalogueDeskImageDto {
    fn from(image: DeskImage) -> Self {
        Self {
            width: image.size.width,
            height: image.size.height,
            url: image.url,
        }
    }
}

impl From<DeskRow> for CatalogueDeskRowDto {
    fn from(row: DeskRow) -> Self {
        let audience = row.offer.as_ref().map(|offer| &offer.audience);
        let (audience, reader_count) = match audience {
            None => (None, 0),
            Some(OfferAudience::Everyone) => (Some(CatalogueAudienceDto::Everyone), 0),
            Some(OfferAudience::Chosen(readers)) => {
                (Some(CatalogueAudienceDto::Chosen), readers.len() as u32)
            }
        };
        Self {
            property_id: row.property_id,
            offer_id: row.offer.as_ref().map(|offer| offer.offer_id),
            code: format!("IM-{:04}", row.code_number),
            title: row.title,
            cover: row.cover.into_iter().map(Into::into).collect(),
            price_cents: row.price_cents,
            is_shown: row.offer.is_some() && row.holds.is_empty(),
            is_reserved: row.is_reserved,
            is_on_site: row.is_on_site,
            audience,
            reader_count,
            holds: row.holds.into_iter().map(Into::into).collect(),
            authorization_ends_on: row.authorization_ends_on.map(|day| day.to_string()),
            restored_from: row.offer.and_then(|offer| offer.restored_from),
            version: row.version,
        }
    }
}

impl From<ShownDraft> for CatalogueDeskDto {
    fn from(shown: ShownDraft) -> Self {
        let draft = shown.draft;
        let photos = draft.photos.into_iter().map(|photo| CatalogueDeskPhotoDto {
            photo_id: photo.photo_id,
            images: photo.images.into_iter().map(Into::into).collect(),
            is_chosen: photo.is_chosen,
            caption: photo.caption,
        });
        Self {
            row: draft.row.into(),
            copy_title: draft.title,
            automatic_title: draft.automatic_title,
            copy_description: draft.description,
            property_description: draft.property_description,
            photos: photos.collect(),
            readers: shown.readers.iter().map(Into::into).collect(),
            absent_readers: shown.absent_readers,
            has_askers: draft.has_askers,
            has_changed_text: draft.has_changed_text,
            new_photos: draft.new_photos,
            source_hash: draft.source_hash,
        }
    }
}

impl CatalogueDeskQuery {
    pub fn asked(self) -> Result<(DeskFilter, PageRequest), UseCaseError> {
        let filter = DeskFilter {
            is_offered: self.is_offered.unwrap_or(true),
            only_ready: self.only_ready.unwrap_or_default(),
            search: self.search.filter(|search| !search.trim().is_empty()),
        };
        Ok((filter, PageRequest::new(self.page, self.per_page)?))
    }
}

impl SaveCatalogueOfferBody {
    pub fn asked(self, property_id: Uuid) -> SaveOfferRequest {
        let photos = self.photos.into_iter().map(|photo| ChosenPhoto {
            photo_id: photo.photo_id,
            caption: photo.caption,
        });
        SaveOfferRequest {
            offer: SaveOffer {
                property_id,
                version: self.version,
                source_hash: self.source_hash,
                title: self.title,
                description: self.description,
                photos: photos.collect(),
                is_checked: self.is_checked,
                accepts_findings: self.accepts_findings,
                seen_photo_ids: self.seen_photo_ids,
                keeps_new_photos: self.keeps_new_photos,
                is_on_site: self.is_on_site,
                audience: None,
                confirms_partners: self.confirms_partners,
            },
            audience: match self.audience {
                _ if !self.is_in_catalogue => AskedAudience::Nobody,
                CatalogueAudienceDto::Everyone => AskedAudience::Everyone,
                CatalogueAudienceDto::Chosen => {
                    AskedAudience::Chosen(self.readers.into_iter().map(Into::into).collect())
                }
            },
        }
    }
}

impl From<CatalogueCreciBody> for TypedCreci {
    fn from(body: CatalogueCreciBody) -> Self {
        Self {
            state: body.state,
            number: body.number,
        }
    }
}
