use time::Date;

use crate::enterprise::entities::DevelopmentData;
use crate::enterprise::value_objects::{Category, Works};

macro_rules! development_changes {
    ($($field:ident: $type:ty),+ $(,)?) => {
        #[derive(Debug, Clone, Default)]
        pub struct DevelopmentChanges {
            $(pub $field: Option<$type>),+
        }

        impl DevelopmentChanges {
            pub fn apply(self, mut data: DevelopmentData) -> DevelopmentData {
                $(if let Some(value) = self.$field {
                    data.$field = value;
                })+
                data
            }
        }
    };
}

development_changes! {
    name: String,
    developer_name: String,
    category: Category,
    works: Option<Works>,
    delivery_month: Option<Date>,
    registration_number: Option<String>,
    differentials: Vec<String>,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    private_notes: Option<String>,
}
