use rust_decimal::Decimal;
use time::Date;

use crate::enterprise::entities::PropertyData;
use crate::enterprise::value_objects::{Category, Guarantee, Purpose, TaxPeriod};

macro_rules! property_changes {
    ($($field:ident: $type:ty),+ $(,)?) => {
        #[derive(Debug, Clone, Default)]
        pub struct PropertyChanges {
            $(pub $field: Option<$type>),+
        }

        impl PropertyChanges {
            pub fn apply(self, mut data: PropertyData) -> PropertyData {
                $(if let Some(value) = self.$field {
                    data.$field = value;
                })+
                data
            }
        }
    };
}

property_changes! {
    purpose: Purpose,
    category: Category,
    manual_title: Option<String>,
    sale_price_cents: Option<i64>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    rent_cents: Option<i64>,
    guarantees: Vec<Guarantee>,
    available_from: Option<Date>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<TaxPeriod>,
    private_area: Option<Decimal>,
    total_area: Option<Decimal>,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    rooms: Option<i16>,
    floors: Option<i16>,
    floor: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    condominium_name: Option<String>,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    private_notes: Option<String>,
}
