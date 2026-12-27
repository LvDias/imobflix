use serde::Serialize;
use utoipa::ToSchema;

use super::listing::{PhotoPlace, SiteImageDto, photo_images};
use super::options::{
    SiteHighlightsSizeDto, SiteLookNoticeKindDto, SiteOpeningSizeDto, SiteReadyLookDto,
};
use super::public::portrait_images;
use crate::application::look::{LookNotice, ShownBlock, ShownLook, ShownPicture};
use crate::enterprise::value_objects::listing_code::slug;
use crate::enterprise::value_objects::{HomeBlock, Look, LookOrigin, Picture};

#[derive(Serialize, ToSchema)]
pub struct SiteLookListingDto {
    title: String,
    #[schema(example = "apartamento-de-3-quartos-setor-exemplo-im-0042")]
    slug: String,
}

#[derive(Serialize, ToSchema)]
pub struct SiteLookPictureDto {
    /// From the smallest to the largest, never empty.
    images: Vec<SiteImageDto>,
    /// The property of the photo, which goes with its title and leads to it. Null: the photo of the broker.
    #[schema(required = true)]
    listing: Option<SiteLookListingDto>,
}

impl SiteLookPictureDto {
    fn new(picture: ShownPicture, place: PhotoPlace) -> Self {
        match picture {
            ShownPicture::Portrait(portrait) => Self {
                images: portrait_images(&portrait, place),
                listing: None,
            },
            ShownPicture::Listing {
                code_number,
                title,
                cover,
            } => Self {
                images: photo_images(&cover, place),
                listing: Some(SiteLookListingDto {
                    slug: slug(&title, code_number),
                    title,
                }),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteOpeningDto {
    size: SiteOpeningSizeDto,
    #[schema(required = true)]
    picture: Option<SiteLookPictureDto>,
}

/// The highlights without any property say that new ones come soon.
#[derive(Serialize, ToSchema)]
#[serde(tag = "block", rename_all = "snake_case")]
pub enum SiteHomeBlockDto {
    Search,
    Highlights { size: SiteHighlightsSizeDto },
    About,
    Areas,
    Contact,
}

#[derive(Serialize, ToSchema)]
pub struct SiteContactPageDto {
    #[schema(required = true)]
    picture: Option<SiteLookPictureDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "How to arrange the pages, with only what there is to show now. The opening comes first, and home has the other blocks in their order"
)]
pub struct SiteLookDto {
    opening: SiteOpeningDto,
    home: Vec<SiteHomeBlockDto>,
    contact_page: SiteContactPageDto,
}

impl SiteLookDto {
    pub fn new(look: ShownLook, place: PhotoPlace) -> Self {
        let shown = |picture: Option<ShownPicture>| {
            picture.map(|picture| SiteLookPictureDto::new(picture, place))
        };
        let home = look.home.into_iter().map(|block| match block {
            ShownBlock::Search => SiteHomeBlockDto::Search,
            ShownBlock::Highlights { size } => SiteHomeBlockDto::Highlights { size: size.into() },
            ShownBlock::About => SiteHomeBlockDto::About,
            ShownBlock::Areas => SiteHomeBlockDto::Areas,
            ShownBlock::Contact => SiteHomeBlockDto::Contact,
        });
        Self {
            home: home.collect(),
            opening: SiteOpeningDto {
                size: look.opening_size.into(),
                picture: shown(look.opening_picture),
            },
            contact_page: SiteContactPageDto {
                picture: shown(look.contact_picture),
            },
        }
    }
}

/// `portrait`: the photo of the broker. `first_highlight`: the cover of the first highlight.
#[derive(Serialize, ToSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SitePictureSourceDto {
    Portrait,
    FirstHighlight,
}

impl From<Picture> for SitePictureSourceDto {
    fn from(picture: Picture) -> Self {
        match picture {
            Picture::Portrait => Self::Portrait,
            Picture::FirstHighlight => Self::FirstHighlight,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteLookOriginDto {
    ready: SiteReadyLookDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplateOpeningDto {
    size: SiteOpeningSizeDto,
    #[schema(required = true)]
    picture: Option<SitePictureSourceDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "block", rename_all = "snake_case")]
pub enum SiteTemplateBlockDto {
    Search,
    Highlights {
        size: SiteHighlightsSizeDto,
        up_to: u8,
    },
    About,
    Areas,
    Contact,
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplateContactPageDto {
    #[schema(required = true)]
    picture: Option<SitePictureSourceDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The blocks as they were chosen, also the ones without anything to show now. from says which template it is a copy of"
)]
pub struct SiteTemplateLookDto {
    from: SiteLookOriginDto,
    opening: SiteTemplateOpeningDto,
    home: Vec<SiteTemplateBlockDto>,
    contact_page: SiteTemplateContactPageDto,
}

impl From<&Look> for SiteTemplateLookDto {
    fn from(look: &Look) -> Self {
        let LookOrigin::Ready(ready) = look.from;
        let home = look.home.iter().map(|block| match *block {
            HomeBlock::Search => SiteTemplateBlockDto::Search,
            HomeBlock::Highlights { size, up_to } => SiteTemplateBlockDto::Highlights {
                size: size.into(),
                up_to,
            },
            HomeBlock::About => SiteTemplateBlockDto::About,
            HomeBlock::Areas => SiteTemplateBlockDto::Areas,
            HomeBlock::Contact => SiteTemplateBlockDto::Contact,
        });
        Self {
            from: SiteLookOriginDto {
                ready: ready.into(),
            },
            opening: SiteTemplateOpeningDto {
                size: look.opening.size.into(),
                picture: look.opening.picture.map(Into::into),
            },
            home: home.collect(),
            contact_page: SiteTemplateContactPageDto {
                picture: look.contact_page.picture.map(Into::into),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplateDto {
    #[schema(example = "Vitrine")]
    name: &'static str,
    look: SiteTemplateLookDto,
}

impl From<&Look> for SiteTemplateDto {
    fn from(look: &Look) -> Self {
        Self {
            name: look.name(),
            look: look.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplatesDto {
    /// The ones of the product, the same for everybody.
    pub ready: Vec<SiteTemplateDto>,
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplatesResponse {
    pub data: SiteTemplatesDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteLookNoticeDto {
    kind: SiteLookNoticeKindDto,
}

impl From<LookNotice> for SiteLookNoticeDto {
    fn from(notice: LookNotice) -> Self {
        Self {
            kind: notice.into(),
        }
    }
}
