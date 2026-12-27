use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use utoipa::ToSchema;
use uuid::Uuid;

use super::listing::{PhotoPlace, SiteImageDto, photo_images};
use super::options::{
    SiteAccentDto, SiteHighlightsSizeDto, SiteLookNoticeKindDto, SiteOpeningSizeDto,
    SiteReadyLookDto,
};
use super::public::portrait_images;
use crate::application::look::{LookNotice, ShownBlock, ShownLook, ShownPicture};
use crate::application::repositories::traits::UnreadableTemplate;
use crate::application::usecases::template::SaveTemplateRequest;
use crate::enterprise::entities::Template;
use crate::enterprise::value_objects::listing_code::{code, slug};
use crate::enterprise::value_objects::{
    ContactPage, HomeBlock, Look, LookOrigin, Opening, Picture, ReadyLook,
};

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

/// `portrait`: the photo of the broker. `first_highlight`: the cover of the first highlight. `photo`: one of a property that is on the site, by the key that its address in the preview has.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SitePictureSourceDto {
    Portrait,
    FirstHighlight,
    Photo { key: Uuid },
}

impl From<Picture> for SitePictureSourceDto {
    fn from(picture: Picture) -> Self {
        match picture {
            Picture::Portrait => Self::Portrait,
            Picture::FirstHighlight => Self::FirstHighlight,
            Picture::Photo { key } => Self::Photo { key },
        }
    }
}

impl From<SitePictureSourceDto> for Picture {
    fn from(picture: SitePictureSourceDto) -> Self {
        match picture {
            SitePictureSourceDto::Portrait => Self::Portrait,
            SitePictureSourceDto::FirstHighlight => Self::FirstHighlight,
            SitePictureSourceDto::Photo { key } => Self::Photo { key },
        }
    }
}

/// One of the two. An own one may have been deleted since then.
#[derive(Serialize, ToSchema)]
pub struct SiteLookOriginDto {
    #[schema(required = true)]
    ready: Option<SiteReadyLookDto>,
    #[schema(required = true)]
    template_id: Option<Uuid>,
}

impl From<LookOrigin> for SiteLookOriginDto {
    fn from(origin: LookOrigin) -> Self {
        let (ready, template_id) = match origin {
            LookOrigin::Ready(ready) => (Some(ready.into()), None),
            LookOrigin::Own { id, .. } => (None, Some(id)),
        };
        Self { ready, template_id }
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct SiteTemplateOpeningDto {
    size: SiteOpeningSizeDto,
    #[schema(required = true)]
    picture: Option<SitePictureSourceDto>,
}

#[derive(Serialize, Deserialize, ToSchema)]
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

#[derive(Serialize, Deserialize, ToSchema)]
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
            from: look.from.into(),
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

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(
    description = "All of it. A block appears once, and contact always: highlights go up to 3 or 6. A photo has to be on the site now"
)]
pub struct SiteArrangementDto {
    opening: SiteTemplateOpeningDto,
    home: Vec<SiteTemplateBlockDto>,
    contact_page: SiteTemplateContactPageDto,
}

impl TryFrom<SiteArrangementDto> for Look {
    type Error = UseCaseError;

    fn try_from(sent: SiteArrangementDto) -> Result<Self, Self::Error> {
        let home = sent.home.into_iter().map(|block| match block {
            SiteTemplateBlockDto::Search => HomeBlock::Search,
            SiteTemplateBlockDto::Highlights { size, up_to } => HomeBlock::Highlights {
                size: size.into(),
                up_to,
            },
            SiteTemplateBlockDto::About => HomeBlock::About,
            SiteTemplateBlockDto::Areas => HomeBlock::Areas,
            SiteTemplateBlockDto::Contact => HomeBlock::Contact,
        });
        let look = Look {
            // Who saves it says which template it is.
            from: LookOrigin::Own {
                id: Uuid::nil(),
                version: 0,
            },
            opening: Opening {
                size: sent.opening.size.into(),
                picture: sent.opening.picture.map(Into::into),
            },
            home: home.collect(),
            contact_page: ContactPage {
                picture: sent.contact_page.picture.map(Into::into),
            },
        };
        match look.is_sound() {
            true => Ok(look),
            false => Err(UseCaseError::validation(
                "look",
                "Confira as partes do modelo.",
            )),
        }
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct SaveSiteTemplateBody {
    /// Only for the account: no page of the site has it.
    #[schema(min_length = 1, max_length = 60)]
    name: String,
    accent: SiteAccentDto,
    look: SiteArrangementDto,
}

impl TryFrom<SaveSiteTemplateBody> for SaveTemplateRequest {
    type Error = UseCaseError;

    fn try_from(body: SaveSiteTemplateBody) -> Result<Self, Self::Error> {
        Ok(Self {
            name: body.name,
            look: body.look.try_into()?,
            accent: body.accent.into(),
        })
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct UpdateSiteTemplateBody {
    pub version: i64,
    #[schema(min_length = 1, max_length = 60)]
    name: String,
    accent: SiteAccentDto,
    look: SiteArrangementDto,
}

impl TryFrom<UpdateSiteTemplateBody> for SaveTemplateRequest {
    type Error = UseCaseError;

    fn try_from(body: UpdateSiteTemplateBody) -> Result<Self, Self::Error> {
        Ok(Self {
            name: body.name,
            look: body.look.try_into()?,
            accent: body.accent.into(),
        })
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct PreviewSiteDraftBody {
    pub accent: SiteAccentDto,
    pub look: SiteArrangementDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplateDto {
    #[schema(example = "Vitrine")]
    name: &'static str,
    look: SiteTemplateLookDto,
}

impl From<ReadyLook> for SiteTemplateDto {
    fn from(ready: ReadyLook) -> Self {
        Self {
            name: ready.name(),
            look: (&ready.look()).into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteOwnTemplateDto {
    id: Uuid,
    version: i64,
    name: String,
    /// It goes to the site with the template. A ready one has none, and leaves the one that the site has.
    accent: SiteAccentDto,
    look: SiteTemplateLookDto,
}

impl From<Template> for SiteOwnTemplateDto {
    fn from(template: Template) -> Self {
        Self {
            id: template.id,
            version: template.version,
            look: (&template.look).into(),
            name: template.name,
            accent: template.accent.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteOwnTemplateResponse {
    pub data: SiteOwnTemplateDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplatesDto {
    /// The ones of the product, the same for everybody.
    pub ready: Vec<SiteTemplateDto>,
    /// The ones that the account made, up to 20, by name.
    pub own: Vec<SiteOwnTemplateDto>,
    /// The ones of the account that this version of the product cannot read. They count for the 20, and can only be deleted.
    pub unreadable: Vec<SiteUnreadableTemplateDto>,
}

#[derive(Serialize, ToSchema)]
pub struct SiteUnreadableTemplateDto {
    id: Uuid,
    version: i64,
    name: String,
}

impl From<UnreadableTemplate> for SiteUnreadableTemplateDto {
    fn from(template: UnreadableTemplate) -> Self {
        Self {
            id: template.id,
            version: template.version,
            name: template.name,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteTemplatesResponse {
    pub data: SiteTemplatesDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteLookNoticeDto {
    kind: SiteLookNoticeKindDto,
    /// The property of a photo that left. Null when it was removed, or when it went back to the site after leaving it.
    #[schema(required = true, example = "IM-0042")]
    code: Option<String>,
}

impl From<LookNotice> for SiteLookNoticeDto {
    fn from(notice: LookNotice) -> Self {
        Self {
            kind: notice.kind.into(),
            code: notice.code_number.map(code),
        }
    }
}
