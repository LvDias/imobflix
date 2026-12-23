use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    Broker,
    Agency,
}

impl Ownership {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Broker => "broker",
            Self::Agency => "agency",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Broker, Self::Agency]
            .into_iter()
            .find(|ownership| ownership.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Registered {
        ownership: Ownership,
        member_id: Uuid,
    },
    SiteForm,
}

impl Origin {
    pub fn ownership(self) -> Ownership {
        match self {
            Self::Registered { ownership, .. } => ownership,
            Self::SiteForm => Ownership::Agency,
        }
    }

    pub fn owner_member_id(self) -> Option<Uuid> {
        self.registered_by()
            .filter(|_| self.ownership() == Ownership::Broker)
    }

    pub fn registered_by(self) -> Option<Uuid> {
        match self {
            Self::Registered { member_id, .. } => Some(member_id),
            Self::SiteForm => None,
        }
    }
}
