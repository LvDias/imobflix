use uuid::Uuid;

use super::ports::{Broker, Highlights, KeyedPhoto, ListingCard, ShownCounts, SitePhoto};
use crate::enterprise::entities::{Portrait, Site};
use crate::enterprise::value_objects::{HighlightsSize, HomeBlock, OpeningSize, Picture};

const LEAST_FOR_A_SEARCH: u64 = 4;
/// Of the first photo, to be shown large.
const LEAST_WIDTH: u32 = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownPicture {
    Portrait(Portrait),
    Listing {
        code_number: i32,
        title: String,
        cover: SitePhoto,
    },
}

impl ShownPicture {
    fn of_listing(card: &ListingCard) -> Self {
        Self::Listing {
            code_number: card.code_number,
            title: card.title.clone(),
            cover: card.cover.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownBlock {
    Search,
    Highlights { size: HighlightsSize },
    About,
    Areas,
    Contact,
}

/// Why something of the look does not appear now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookNoticeKind {
    NoPortrait,
    OpeningPhotoLeft,
    ContactPhotoLeft,
    OpeningInHighlights,
    NoListings,
    FewListings,
    SmallFirstPhoto,
    NoPresentation,
    NoAreas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookNotice {
    pub kind: LookNoticeKind,
    /// The property of a photo that left. `None` when it was removed, or its photos were chosen again.
    pub code_number: Option<i32>,
}

impl From<LookNoticeKind> for LookNotice {
    fn from(kind: LookNoticeKind) -> Self {
        Self {
            kind,
            code_number: None,
        }
    }
}

/// The look with only what there is to show, at this reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownLook {
    pub opening_size: OpeningSize,
    pub opening_picture: Option<ShownPicture>,
    pub home: Vec<ShownBlock>,
    pub contact_picture: Option<ShownPicture>,
    pub notices: Vec<LookNotice>,
}

enum Kept {
    Shown(ShownPicture),
    /// With the number of its property, when there is one.
    Left(Option<i32>),
}

fn kept(photos: &[KeyedPhoto], key: Uuid) -> Kept {
    let found = photos.iter().find(|photo| photo.public_key == key);
    let shown = found.and_then(|found| Some((found.code_number, found.shown.clone()?)));
    match shown {
        Some((code_number, shown)) => Kept::Shown(ShownPicture::Listing {
            code_number,
            title: shown.title,
            cover: shown.photo,
        }),
        None => Kept::Left(found.map(|found| found.code_number)),
    }
}

/// `highlights` stays with as many as the look shows. `photos` are the ones of `Look::photo_keys`, read now.
pub fn arrange(
    site: &Site,
    broker: &Broker,
    counts: &ShownCounts,
    highlights: &mut Highlights,
    photos: &[KeyedPhoto],
) -> ShownLook {
    use LookNoticeKind::{
        ContactPhotoLeft, FewListings, NoAreas, NoListings, NoPortrait, NoPresentation,
        OpeningInHighlights, OpeningPhotoLeft, SmallFirstPhoto,
    };
    let look = &site.look;
    let own = || site.portrait.clone().map(ShownPicture::Portrait);
    let first = || highlights.items.first().map(ShownPicture::of_listing);
    let shown_up_to = look.home.iter().find_map(|block| match block {
        HomeBlock::Highlights { up_to, .. } => Some(usize::from(*up_to)),
        _ => None,
    });
    let highlighted = highlights.items.iter().take(shown_up_to.unwrap_or(0));
    let highlighted: Vec<i32> = highlighted.map(|card| card.code_number).collect();
    let mut notices: Vec<LookNotice> = Vec::new();
    let mut left = |kind, code_number| notices.push(LookNotice { kind, code_number });
    // A property is in the home once, and the highlights are its place.
    let opening_picture = match look.opening.picture {
        Some(Picture::FirstHighlight) if !look.has_highlights() => first().or_else(own),
        Some(Picture::FirstHighlight) => {
            if !highlighted.is_empty() {
                left(OpeningInHighlights, None);
            }
            own()
        }
        Some(Picture::Photo { key }) => match kept(photos, key) {
            Kept::Shown(ShownPicture::Listing { code_number, .. })
                if highlighted.contains(&code_number) =>
            {
                left(OpeningInHighlights, None);
                own()
            }
            Kept::Shown(picture) => Some(picture),
            // Never the first highlight in its place.
            Kept::Left(code_number) => {
                left(OpeningPhotoLeft, code_number);
                own()
            }
        },
        Some(Picture::Portrait) => own(),
        None => None,
    };
    let contact_picture = match look.contact_page.picture {
        Some(Picture::Portrait) => own().or_else(first),
        Some(Picture::FirstHighlight) => first().or_else(own),
        Some(Picture::Photo { key }) => match kept(photos, key) {
            Kept::Shown(picture) => Some(picture),
            Kept::Left(code_number) => {
                left(ContactPhotoLeft, code_number);
                first().or_else(own)
            }
        },
        None => None,
    };
    let mut home = Vec::new();
    for block in &look.home {
        match *block {
            HomeBlock::Search if counts.total == 0 => {
                notices.push(NoListings.into());
                // They say that new ones come soon, also in a look without them.
                if shown_up_to.is_none() {
                    home.push(ShownBlock::Highlights {
                        size: HighlightsSize::Equal,
                    });
                }
            }
            HomeBlock::Search if counts.total < LEAST_FOR_A_SEARCH => {
                notices.push(FewListings.into());
            }
            HomeBlock::Search => home.push(ShownBlock::Search),
            HomeBlock::Highlights { size, .. } => {
                if counts.total == 0 {
                    notices.push(NoListings.into());
                }
                let is_small = highlights.items.first().is_some_and(is_small);
                let size = match size {
                    HighlightsSize::FirstLarge if highlights.items.len() == 2 => {
                        HighlightsSize::Equal
                    }
                    HighlightsSize::FirstLarge if is_small => {
                        notices.push(SmallFirstPhoto.into());
                        HighlightsSize::Equal
                    }
                    size => size,
                };
                home.push(ShownBlock::Highlights { size });
            }
            HomeBlock::About if broker.presentation.is_none() => {
                notices.push(NoPresentation.into());
            }
            HomeBlock::About => home.push(ShownBlock::About),
            HomeBlock::Areas if broker.cities.is_empty() && broker.neighborhoods.is_empty() => {
                notices.push(NoAreas.into());
            }
            HomeBlock::Areas => home.push(ShownBlock::Areas),
            HomeBlock::Contact => home.push(ShownBlock::Contact),
        }
    }
    let chosen = [look.opening.picture, look.contact_page.picture];
    if site.portrait.is_none() && chosen.contains(&Some(Picture::Portrait)) {
        notices.insert(0, NoPortrait.into());
    }
    // Two blocks may have the same reason, and not one after the other.
    let mut said = Vec::new();
    notices.retain(|notice| {
        let is_new = !said.contains(&notice.kind);
        said.push(notice.kind);
        is_new
    });
    if let Some(up_to) = shown_up_to {
        highlights.items.truncate(up_to);
    }
    ShownLook {
        opening_size: look.opening.size,
        opening_picture,
        home,
        contact_picture,
        notices,
    }
}

fn is_small(first: &ListingCard) -> bool {
    let widths = first.cover.sizes.iter().map(|size| size.width);
    widths.max().unwrap_or_default() < LEAST_WIDTH
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;
    use crate::application::fakes::{broker, listing, rent, sale};
    use crate::application::ports::ShownPhoto;
    use crate::enterprise::entities::PortraitSize;
    use crate::enterprise::value_objects::{Look, ReadyLook};

    fn portrait() -> Portrait {
        Portrait {
            key: Uuid::nil(),
            source: "photos/first.jpg".into(),
            sizes: vec![PortraitSize {
                width: 960,
                height: 960,
            }],
        }
    }

    /// Of the property with this number.
    fn key(code_number: i32) -> Uuid {
        Uuid::from_u128(code_number.unsigned_abs().into())
    }

    fn photo_of(code_number: i32) -> Option<Picture> {
        Some(Picture::Photo {
            key: key(code_number),
        })
    }

    /// Number 99 left the site, and nothing is known of any other one that is not there.
    fn photos(highlights: &Highlights) -> Vec<KeyedPhoto> {
        let shown = highlights.items.iter().map(|card| KeyedPhoto {
            public_key: card.cover.public_key,
            code_number: card.code_number,
            shown: Some(ShownPhoto {
                title: card.title.clone(),
                photo: card.cover.clone(),
            }),
        });
        let left = KeyedPhoto {
            public_key: key(99),
            code_number: 99,
            shown: None,
        };
        shown.chain([left]).collect()
    }

    /// Of a site with `count` properties, all of them highlights.
    fn shown(look: &Look, has_portrait: bool, count: i32) -> (ShownLook, Vec<i32>) {
        let site = Site {
            look: look.clone(),
            portrait: has_portrait.then(portrait),
            ..Site::not_saved(Uuid::nil(), Uuid::nil(), OffsetDateTime::UNIX_EPOCH)
        };
        let mut highlights = Highlights {
            are_chosen: true,
            items: (1..=count)
                .map(|code_number| {
                    let mut card = listing(code_number, sale(), rent()).card;
                    card.cover.public_key = key(code_number);
                    card
                })
                .collect(),
        };
        let photos = photos(&highlights);
        let counts = ShownCounts {
            total: u64::try_from(count).unwrap(),
            purposes: Vec::new(),
        };
        let shown = arrange(&site, &broker(), &counts, &mut highlights, &photos);
        let codes = highlights.items.iter().map(|card| card.code_number);
        (shown, codes.collect())
    }

    fn whose(picture: Option<&ShownPicture>) -> Option<i32> {
        picture.map(|picture| match picture {
            ShownPicture::Portrait(_) => 0,
            ShownPicture::Listing { code_number, .. } => *code_number,
        })
    }

    /// Any arrangement that is sound, always the same ones.
    fn drawn(count: usize) -> Vec<Look> {
        let mut state: u64 = 20_261_226;
        let mut next = |under: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from((state >> 33) % under).unwrap()
        };
        let pictures = [
            None,
            Some(Picture::Portrait),
            Some(Picture::FirstHighlight),
            photo_of(1),
            photo_of(5),
            photo_of(99),
        ];
        let mut looks = Vec::new();
        while looks.len() < count {
            let sizes = [
                HighlightsSize::FirstLarge,
                HighlightsSize::Equal,
                HighlightsSize::List,
            ];
            let mut home = vec![HomeBlock::Contact];
            for block in [
                HomeBlock::Search,
                HomeBlock::Highlights {
                    size: sizes[next(3)],
                    up_to: [3, 6][next(2)],
                },
                HomeBlock::About,
                HomeBlock::Areas,
            ] {
                if next(4) > 0 {
                    let places = u64::try_from(home.len()).unwrap() + 1;
                    home.insert(next(places), block);
                }
            }
            let mut look = Look::default();
            look.opening.size = [OpeningSize::Large, OpeningSize::Small][next(2)];
            look.opening.picture = pictures[next(6)];
            look.contact_page.picture = pictures[next(6)];
            look.home = home;
            looks.push(look);
        }
        looks
    }

    #[test]
    fn no_home_has_the_picture_of_a_property_twice() {
        let ready = ReadyLook::ALL.map(ReadyLook::look);
        let mut with_a_property = 0;
        for look in ready.into_iter().chain(drawn(200)) {
            assert!(look.is_sound(), "{look:?}");
            for (has_portrait, count) in [(true, 7), (false, 7), (true, 1), (false, 1), (false, 0)]
            {
                let (shown, highlights) = shown(&look, has_portrait, count);
                let has_highlights = shown
                    .home
                    .iter()
                    .any(|block| matches!(block, ShownBlock::Highlights { .. }));
                let opening = whose(shown.opening_picture.as_ref()).filter(|code| *code > 0);
                if let Some(code) = opening {
                    with_a_property += 1;
                    assert!(!(has_highlights && highlights.contains(&code)), "{look:?}");
                }
                // The property never leaves the highlights because of the opening.
                assert_eq!(highlights.first(), (count > 0).then_some(&1));
            }
        }
        assert!(with_a_property > 0);
    }

    #[test]
    fn each_reason_is_said_once_whatever_the_order_of_the_blocks() {
        let look = Look {
            home: vec![
                HomeBlock::Search,
                HomeBlock::Areas,
                HomeBlock::Highlights {
                    size: HighlightsSize::Equal,
                    up_to: 3,
                },
                HomeBlock::Contact,
            ],
            ..Look::default()
        };
        let site = Site {
            look,
            portrait: Some(portrait()),
            ..Site::not_saved(Uuid::nil(), Uuid::nil(), OffsetDateTime::UNIX_EPOCH)
        };
        let mut nowhere = broker();
        nowhere.cities.clear();
        nowhere.neighborhoods.clear();
        let counts = ShownCounts {
            total: 0,
            purposes: Vec::new(),
        };
        let mut none = Highlights {
            are_chosen: false,
            items: Vec::new(),
        };
        let shown = arrange(&site, &nowhere, &counts, &mut none, &[]);
        let kinds: Vec<_> = shown.notices.iter().map(|notice| notice.kind).collect();
        assert_eq!(kinds, [LookNoticeKind::NoListings, LookNoticeKind::NoAreas]);
    }

    #[test]
    fn the_opening_and_the_contact_have_each_its_own_order() {
        let with_highlights = ReadyLook::Showcase.look();
        let mut without = with_highlights.clone();
        without.home = vec![HomeBlock::Contact];
        for (look, picture, has_portrait, count, opening, contact) in [
            (
                &with_highlights,
                Picture::Portrait,
                true,
                6,
                Some(0),
                Some(0),
            ),
            (&with_highlights, Picture::Portrait, false, 6, None, Some(1)),
            (&with_highlights, Picture::Portrait, false, 0, None, None),
            (
                &with_highlights,
                Picture::FirstHighlight,
                true,
                6,
                Some(0),
                Some(1),
            ),
            (
                &with_highlights,
                Picture::FirstHighlight,
                false,
                6,
                None,
                Some(1),
            ),
            (&without, Picture::FirstHighlight, true, 6, Some(1), Some(1)),
            (&without, Picture::FirstHighlight, true, 0, Some(0), Some(0)),
            (&without, Picture::FirstHighlight, false, 0, None, None),
        ] {
            let mut look = look.clone();
            look.opening.picture = Some(picture);
            look.contact_page.picture = Some(picture);
            let (shown, _) = shown(&look, has_portrait, count);
            let pictures = [&shown.opening_picture, &shown.contact_picture];
            assert_eq!(
                pictures.map(|picture| whose(picture.as_ref())),
                [opening, contact],
                "{picture:?} {has_portrait} {count}"
            );
        }
    }

    #[test]
    fn a_chosen_photo_appears_while_its_property_does_and_only_once_in_the_home() {
        use LookNoticeKind::{ContactPhotoLeft, OpeningInHighlights, OpeningPhotoLeft};
        let mut with_three = ReadyLook::Portrait.look();
        with_three.contact_page.picture = None;
        let mut without = with_three.clone();
        without.home = vec![HomeBlock::Contact];
        let seen = |look: &Look, has_portrait: bool| {
            let (shown, _) = shown(look, has_portrait, 6);
            let pictures = [&shown.opening_picture, &shown.contact_picture];
            let said = shown.notices.iter();
            let said = said.map(|notice| (notice.kind, notice.code_number));
            (
                pictures.map(|picture| whose(picture.as_ref())),
                said.collect::<Vec<_>>(),
            )
        };
        for (home, code_number, with_portrait, alone, said) in [
            (&without, 1, Some(1), Some(1), None),
            (&with_three, 5, Some(5), Some(5), None),
            (
                &with_three,
                3,
                Some(0),
                None,
                Some((OpeningInHighlights, None)),
            ),
            (
                &without,
                99,
                Some(0),
                None,
                Some((OpeningPhotoLeft, Some(99))),
            ),
            (&without, 50, Some(0), None, Some((OpeningPhotoLeft, None))),
        ] {
            let mut look = home.clone();
            look.opening.picture = photo_of(code_number);
            let said: Vec<_> = said.into_iter().collect();
            for (has_portrait, opening) in [(true, with_portrait), (false, alone)] {
                let expected = ([opening, None], said.clone());
                assert_eq!(seen(&look, has_portrait), expected, "{code_number}");
            }
        }

        // The page Contato is another one: the highlights are not in it.
        for (code_number, picture, said) in
            [(1, 1, None), (99, 1, Some((ContactPhotoLeft, Some(99))))]
        {
            let mut look = with_three.clone();
            look.opening.picture = None;
            look.contact_page.picture = photo_of(code_number);
            let expected = ([None, Some(picture)], said.into_iter().collect());
            assert_eq!(seen(&look, true), expected);
        }
    }

    #[test]
    fn without_any_property_a_look_of_any_order_says_so_once() {
        let mut look = Look {
            home: vec![HomeBlock::Search, HomeBlock::Contact],
            ..Look::default()
        };
        let expected = [
            ShownBlock::Highlights {
                size: HighlightsSize::Equal,
            },
            ShownBlock::Contact,
        ];
        assert_eq!(shown(&look, true, 0).0.home, expected);
        assert_eq!(shown(&look, true, 1).0.home, [ShownBlock::Contact]);

        look.home = vec![
            HomeBlock::Search,
            HomeBlock::About,
            HomeBlock::Highlights {
                size: HighlightsSize::Equal,
                up_to: 3,
            },
            HomeBlock::Contact,
        ];
        let site = Site {
            look,
            portrait: Some(portrait()),
            ..Site::not_saved(Uuid::nil(), Uuid::nil(), OffsetDateTime::UNIX_EPOCH)
        };
        let mut nobody = broker();
        nobody.presentation = None;
        let mut none = Highlights {
            are_chosen: false,
            items: Vec::new(),
        };
        let shown = arrange(&site, &nobody, &ShownCounts::default(), &mut none, &[]);
        let kinds: Vec<_> = shown.notices.iter().map(|notice| notice.kind).collect();
        assert_eq!(
            kinds,
            [LookNoticeKind::NoListings, LookNoticeKind::NoPresentation]
        );
    }
}
