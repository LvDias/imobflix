use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The templates of the product. A new version of one does not change a site that uses it: the site has its copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadyLook {
    #[default]
    Showcase,
    Portrait,
    Direct,
    Districts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookOrigin {
    Ready(ReadyLook),
    /// Of the account, and in which version it was copied.
    Own {
        id: Uuid,
        version: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Picture {
    /// The photo of the broker.
    Portrait,
    /// The cover of the first highlight.
    FirstHighlight,
    /// One chosen for the site, by its public key. Whether it appears is decided at each reading.
    Photo { key: Uuid },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningSize {
    Large,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightsSize {
    FirstLarge,
    Equal,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub size: OpeningSize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "block", rename_all = "snake_case", deny_unknown_fields)]
pub enum HomeBlock {
    Search,
    Highlights { size: HighlightsSize, up_to: u8 },
    About,
    Areas,
    Contact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactPage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
}

/// How the pages are arranged. It never has a text nor a rule of what is public, and what cannot leave a site is not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// Only for the panel.
    pub from: LookOrigin,
    pub opening: Opening,
    pub home: Vec<HomeBlock>,
    pub contact_page: ContactPage,
}

impl ReadyLook {
    pub const ALL: [Self; 4] = [
        Self::Showcase,
        Self::Portrait,
        Self::Direct,
        Self::Districts,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Showcase => "showcase",
            Self::Portrait => "portrait",
            Self::Direct => "direct",
            Self::Districts => "districts",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Showcase => "Vitrine",
            Self::Portrait => "Apresentação",
            Self::Direct => "Busca primeiro",
            Self::Districts => "Bairros",
        }
    }

    pub fn look(self) -> Look {
        use HomeBlock::{About, Areas, Contact, Highlights, Search};
        let highlights = |size, up_to| Highlights { size, up_to };
        let (size, picture, home, of_contact) = match self {
            Self::Showcase => (
                OpeningSize::Large,
                Some(Picture::Portrait),
                vec![
                    Search,
                    highlights(HighlightsSize::FirstLarge, 6),
                    Areas,
                    Contact,
                ],
                Some(Picture::FirstHighlight),
            ),
            Self::Portrait => (
                OpeningSize::Large,
                Some(Picture::Portrait),
                vec![About, highlights(HighlightsSize::Equal, 3), Areas, Contact],
                Some(Picture::Portrait),
            ),
            Self::Direct => (
                OpeningSize::Small,
                None,
                vec![Search, highlights(HighlightsSize::Equal, 6), Contact],
                None,
            ),
            Self::Districts => (
                OpeningSize::Small,
                Some(Picture::Portrait),
                vec![Areas, Search, highlights(HighlightsSize::List, 6), Contact],
                Some(Picture::FirstHighlight),
            ),
        };
        Look {
            from: LookOrigin::Ready(self),
            opening: Opening { size, picture },
            home,
            contact_page: ContactPage {
                picture: of_contact,
            },
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        ReadyLook::default().look()
    }
}

impl Look {
    /// Each block at most once, and the contact always.
    pub fn is_sound(&self) -> bool {
        let kinds: Vec<_> = self.home.iter().map(std::mem::discriminant).collect();
        let is_repeated = |(at, kind)| kinds[..at].contains(kind);
        let has_contact = self.home.contains(&HomeBlock::Contact);
        let is_counted = |block: &HomeBlock| match block {
            HomeBlock::Highlights { up_to, .. } => [3, 6].contains(up_to),
            _ => true,
        };
        has_contact
            && !kinds.iter().enumerate().any(is_repeated)
            && self.home.iter().all(is_counted)
    }

    /// For the audit, which never has a name that somebody typed.
    pub fn key(&self) -> &'static str {
        match self.from {
            LookOrigin::Ready(ready) => ready.as_str(),
            LookOrigin::Own { .. } => "own",
        }
    }

    pub fn has_highlights(&self) -> bool {
        let is_one = |block: &HomeBlock| matches!(block, HomeBlock::Highlights { .. });
        self.home.iter().any(is_one)
    }

    /// The photos of properties, by their public keys.
    pub fn photo_keys(&self) -> Vec<Uuid> {
        let pictures = [self.opening.picture, self.contact_page.picture].into_iter();
        let keys = pictures.filter_map(|picture| match picture {
            Some(Picture::Photo { key }) => Some(key),
            _ => None,
        });
        keys.collect()
    }

    /// Whether the pages are arranged in the same way, whatever template each one came from.
    pub fn is_arranged_as(&self, other: &Self) -> bool {
        (&self.opening, &self.home, &self.contact_page)
            == (&other.opening, &other.home, &other.contact_page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_one_is_sound_and_is_not_the_same_as_another() {
        for (at, ready) in ReadyLook::ALL.into_iter().enumerate() {
            let look = ready.look();
            assert!(look.is_sound(), "{ready:?}");
            assert_eq!(look.key(), ready.as_str());
            for other in &ReadyLook::ALL[..at] {
                let other = other.look();
                assert_ne!(
                    (other.opening, other.home),
                    (look.opening, look.home.clone())
                );
            }
        }
    }

    #[test]
    fn a_repeated_block_or_none_of_contact_is_not_sound() {
        let look = Look::default();
        let with = |change: fn(&mut Vec<HomeBlock>)| {
            let mut look = look.clone();
            change(&mut look.home);
            look.is_sound()
        };
        assert!(with(|home| home.reverse()));
        assert!(!with(|home| home.push(HomeBlock::Search)));
        assert!(!with(|home| {
            home.pop();
        }));
        assert!(!with(|home| {
            home[1] = HomeBlock::Highlights {
                size: HighlightsSize::Equal,
                up_to: 12,
            }
        }));
    }
}
