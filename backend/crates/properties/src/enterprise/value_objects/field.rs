use super::options::{Category, Family, Purpose};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    SalePrice,
    AcceptsFinancing,
    AcceptsExchange,
    Rent,
    Guarantees,
    AvailableFrom,
    PrivateArea,
    Bedrooms,
    Suites,
    Bathrooms,
    PrivateBathroom,
    Rooms,
    Floors,
    ParkingSpaces,
    Floor,
    BuiltIn,
    Furnished,
    CondominiumName,
}

impl Field {
    pub const ALL: &[Self] = &[
        Self::SalePrice,
        Self::AcceptsFinancing,
        Self::AcceptsExchange,
        Self::Rent,
        Self::Guarantees,
        Self::AvailableFrom,
        Self::PrivateArea,
        Self::Bedrooms,
        Self::Suites,
        Self::Bathrooms,
        Self::PrivateBathroom,
        Self::Rooms,
        Self::Floors,
        Self::ParkingSpaces,
        Self::Floor,
        Self::BuiltIn,
        Self::Furnished,
        Self::CondominiumName,
    ];

    pub fn fits(self, purpose: Purpose, category: Category) -> bool {
        use Family::{Apartment, Commercial, House, Land, Rural};
        let family = category.family();
        match self {
            Self::SalePrice | Self::AcceptsFinancing | Self::AcceptsExchange => purpose.has_sale(),
            Self::Rent | Self::Guarantees | Self::AvailableFrom => purpose.has_rent(),
            Self::PrivateArea | Self::Bathrooms | Self::BuiltIn | Self::Furnished => family != Land,
            Self::Bedrooms | Self::Suites => matches!(family, Apartment | House | Rural),
            Self::PrivateBathroom | Self::Rooms | Self::Floors => family == Commercial,
            Self::ParkingSpaces => matches!(family, Apartment | House | Commercial),
            Self::Floor => matches!(family, Apartment | Commercial),
            Self::CondominiumName => family != House || category == Category::CondominiumHouse,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SalePrice => "sale_price_cents",
            Self::AcceptsFinancing => "accepts_financing",
            Self::AcceptsExchange => "accepts_exchange",
            Self::Rent => "rent_cents",
            Self::Guarantees => "guarantees",
            Self::AvailableFrom => "available_from",
            Self::PrivateArea => "private_area",
            Self::Bedrooms => "bedrooms",
            Self::Suites => "suites",
            Self::Bathrooms => "bathrooms",
            Self::PrivateBathroom => "private_bathroom",
            Self::Rooms => "rooms",
            Self::Floors => "floors",
            Self::ParkingSpaces => "parking_spaces",
            Self::Floor => "floor",
            Self::BuiltIn => "built_in",
            Self::Furnished => "furnished",
            Self::CondominiumName => "condominium_name",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SalePrice => "preço de venda",
            Self::AcceptsFinancing => "aceita financiamento",
            Self::AcceptsExchange => "aceita permuta",
            Self::Rent => "aluguel",
            Self::Guarantees => "garantias aceitas",
            Self::AvailableFrom => "disponível a partir de",
            Self::PrivateArea => "área privativa ou construída",
            Self::Bedrooms => "quartos",
            Self::Suites => "suítes",
            Self::Bathrooms => "banheiros",
            Self::PrivateBathroom => "banheiro privativo",
            Self::Rooms => "salas",
            Self::Floors => "andares",
            Self::ParkingSpaces => "vagas",
            Self::Floor => "andar",
            Self::BuiltIn => "ano de construção",
            Self::Furnished => "mobiliado",
            Self::CondominiumName => "condomínio",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_category_has_the_fields_of_the_table_of_the_spec() {
        let of_category = &Field::ALL[6..];
        for (categories, expected) in [
            (
                &Category::ALL[..5],
                "private_area bedrooms suites bathrooms parking_spaces floor built_in furnished condominium_name",
            ),
            (
                &Category::ALL[5..7],
                "private_area bedrooms suites bathrooms parking_spaces built_in furnished",
            ),
            (
                &Category::ALL[7..8],
                "private_area bedrooms suites bathrooms parking_spaces built_in furnished condominium_name",
            ),
            (
                &Category::ALL[8..12],
                "private_area bathrooms private_bathroom rooms floors parking_spaces floor built_in furnished condominium_name",
            ),
            (&Category::ALL[12..14], "condominium_name"),
            (
                &Category::ALL[14..],
                "private_area bedrooms suites bathrooms built_in furnished condominium_name",
            ),
        ] {
            for category in categories {
                let fields: Vec<_> = of_category
                    .iter()
                    .filter(|field| field.fits(Purpose::Sale, *category))
                    .map(|field| field.as_str())
                    .collect();
                assert_eq!(fields.join(" "), expected, "{category:?}");
            }
        }
    }

    #[test]
    fn the_purpose_decides_the_fields_of_sale_and_of_rent() {
        for (purpose, sale, rent) in [
            (Purpose::Sale, true, false),
            (Purpose::Rent, false, true),
            (Purpose::SaleAndRent, true, true),
        ] {
            for (index, field) in Field::ALL[..6].iter().enumerate() {
                let expected = if index < 3 { sale } else { rent };
                assert_eq!(field.fits(purpose, Category::Lot), expected, "{field:?}");
            }
        }
    }
}
