use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::enterprise::value_objects::{LeadIntent, LeadSource, PartyRole, PropertyUse, StageKind};

macro_rules! option_dtos {
    ($($dto:ident = $option:ident { $($variant:ident),+ $(,)? })+) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
            #[serde(rename_all = "snake_case")]
            pub enum $dto {
                $($variant),+
            }

            impl From<$option> for $dto {
                fn from(option: $option) -> Self {
                    match option {
                        $($option::$variant => Self::$variant),+
                    }
                }
            }

            impl From<$dto> for $option {
                fn from(dto: $dto) -> Self {
                    match dto {
                        $($dto::$variant => Self::$variant),+
                    }
                }
            }
        )+
    };
}

option_dtos! {
    StageKindDto = StageKind { New, Open, Documentation, Closed, Lost }
    LeadIntentDto = LeadIntent { Buy, Sell }
    LeadSourceDto = LeadSource { Organic, Ad, Repurchase, Action, AgencyList, Site, Other }
    PartyRoleDto = PartyRole { Buyer, CoBuyer, Seller }
    PropertyUseDto = PropertyUse { Residential, Commercial }
}

pub fn sent<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}
