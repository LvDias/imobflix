use super::ports::{Broker, Highlights, ListingCard, ShownCounts, SitePhoto};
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
pub enum LookNotice {
    NoPortrait,
    NoListings,
    FewListings,
    SmallFirstPhoto,
    NoPresentation,
    NoAreas,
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

/// `highlights` stays with as many as the look shows.
pub fn arrange(
    site: &Site,
    broker: &Broker,
    counts: &ShownCounts,
    highlights: &mut Highlights,
) -> ShownLook {
    let look = &site.look;
    let own = || site.portrait.clone().map(ShownPicture::Portrait);
    let first = || highlights.items.first().map(ShownPicture::of_listing);
    let has_highlights = |block: &HomeBlock| matches!(block, HomeBlock::Highlights { .. });
    // A property is in the home once, and the highlights are its place.
    let opening_picture = match look.opening.picture {
        Some(Picture::FirstHighlight) if !look.home.iter().any(has_highlights) => {
            first().or_else(own)
        }
        Some(_) => own(),
        None => None,
    };
    let contact_picture = match look.contact_page.picture {
        Some(Picture::Portrait) => own().or_else(first),
        Some(Picture::FirstHighlight) => first().or_else(own),
        None => None,
    };
    let mut notices = Vec::new();
    let mut home = Vec::new();
    let mut shown_up_to = None;
    for block in &look.home {
        match *block {
            HomeBlock::Search if counts.total == 0 => notices.push(LookNotice::NoListings),
            HomeBlock::Search if counts.total < LEAST_FOR_A_SEARCH => {
                notices.push(LookNotice::FewListings);
            }
            HomeBlock::Search => home.push(ShownBlock::Search),
            HomeBlock::Highlights { size, up_to } => {
                shown_up_to = Some(usize::from(up_to));
                if counts.total == 0 {
                    notices.push(LookNotice::NoListings);
                }
                let is_small = highlights.items.first().is_some_and(is_small);
                let size = match size {
                    HighlightsSize::FirstLarge if highlights.items.len() == 2 => {
                        HighlightsSize::Equal
                    }
                    HighlightsSize::FirstLarge if is_small => {
                        notices.push(LookNotice::SmallFirstPhoto);
                        HighlightsSize::Equal
                    }
                    size => size,
                };
                home.push(ShownBlock::Highlights { size });
            }
            HomeBlock::About if broker.presentation.is_none() => {
                notices.push(LookNotice::NoPresentation);
            }
            HomeBlock::About => home.push(ShownBlock::About),
            HomeBlock::Areas if broker.cities.is_empty() && broker.neighborhoods.is_empty() => {
                notices.push(LookNotice::NoAreas);
            }
            HomeBlock::Areas => home.push(ShownBlock::Areas),
            HomeBlock::Contact => home.push(ShownBlock::Contact),
        }
    }
    let chosen = [look.opening.picture, look.contact_page.picture];
    if site.portrait.is_none() && chosen.contains(&Some(Picture::Portrait)) {
        notices.insert(0, LookNotice::NoPortrait);
    }
    // Two blocks may have the same reason, and not one after the other.
    let mut said = Vec::new();
    notices.retain(|notice| {
        let is_new = !said.contains(notice);
        said.push(*notice);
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
                .map(|code_number| listing(code_number, sale(), rent()).card)
                .collect(),
        };
        let counts = ShownCounts {
            total: u64::try_from(count).unwrap(),
            purposes: Vec::new(),
        };
        let shown = arrange(&site, &broker(), &counts, &mut highlights);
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
        let pictures = [None, Some(Picture::Portrait), Some(Picture::FirstHighlight)];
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
            look.opening.picture = pictures[next(3)];
            look.contact_page.picture = pictures[next(3)];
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
        let shown = arrange(&site, &nowhere, &counts, &mut none);
        assert_eq!(shown.notices, [LookNotice::NoListings, LookNotice::NoAreas]);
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
}
