use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::price_list::PlanPrice;
use super::property::PropertyData;
use crate::enterprise::value_objects::{AreaUnit, Availability, Category, Purpose, text};

pub const MAX_FLOOR_PLANS: i64 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorPlanData {
    pub name: String,
    pub category: Category,
    pub private_area: Option<Decimal>,
    pub total_area: Option<Decimal>,
    pub bedrooms: Option<i16>,
    pub suites: Option<i16>,
    pub bathrooms: Option<i16>,
    pub parking_spaces: Option<i16>,
    pub rooms: Option<i16>,
    pub floors: Option<i16>,
    pub private_bathroom: Option<bool>,
    pub availability: Availability,
}

impl FloorPlanData {
    fn checked(mut self) -> Result<Self, UseCaseError> {
        self.name = text::required("name", self.name, text::SHORT, "Informe o nome da planta.")?;
        // The same fields and limits of a property for sale.
        PropertyData {
            private_area: self.private_area,
            total_area: self.total_area,
            bedrooms: self.bedrooms,
            suites: self.suites,
            bathrooms: self.bathrooms,
            parking_spaces: self.parking_spaces,
            rooms: self.rooms,
            floors: self.floors,
            private_bathroom: self.private_bathroom,
            ..PropertyData::new(Purpose::Sale, self.category, Default::default())
        }
        .check_measures()?;
        Ok(self)
    }

    /// Only the names, for the audit.
    pub fn changed_fields(&self, after: &Self) -> Vec<&'static str> {
        [
            ("name", self.name != after.name),
            ("category", self.category != after.category),
            (
                "area",
                (self.private_area, self.total_area) != (after.private_area, after.total_area),
            ),
            (
                "rooms",
                [
                    self.bedrooms,
                    self.suites,
                    self.bathrooms,
                    self.parking_spaces,
                    self.rooms,
                    self.floors,
                ] != [
                    after.bedrooms,
                    after.suites,
                    after.bathrooms,
                    after.parking_spaces,
                    after.rooms,
                    after.floors,
                ] || self.private_bathroom != after.private_bathroom,
            ),
            ("availability", self.availability != after.availability),
        ]
        .into_iter()
        .filter_map(|(field, is_changed)| is_changed.then_some(field))
        .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorPlanRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub development_id: Uuid,
    pub version: i64,
    /// The day somebody last checked the availability.
    pub checked_on: Date,
    pub data: FloorPlanData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorPlan(FloorPlanRecord);

impl FloorPlan {
    pub fn new(
        workspace_id: Uuid,
        development_id: Uuid,
        data: FloorPlanData,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        Ok(Self(FloorPlanRecord {
            id: Uuid::now_v7(),
            workspace_id,
            development_id,
            version: 1,
            checked_on: today,
            data: data.checked()?,
        }))
    }

    pub fn restore(record: FloorPlanRecord) -> Self {
        Self(record)
    }

    pub fn changed(
        &self,
        expected_version: i64,
        data: FloorPlanData,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        let data = data.checked()?;
        let is_checked = data.availability != self.0.data.availability;
        Ok(Self(FloorPlanRecord {
            checked_on: if is_checked { today } else { self.0.checked_on },
            data,
            ..next.0
        }))
    }

    pub fn checked(
        &self,
        expected_version: i64,
        availability: Availability,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        let data = FloorPlanData {
            availability,
            ..next.0.data
        };
        Ok(Self(FloorPlanRecord {
            checked_on: today,
            data,
            ..next.0
        }))
    }

    pub fn touched(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        if self.0.version != expected_version {
            return Err(UseCaseError::Conflict("floor plan".into()));
        }
        Ok(Self(FloorPlanRecord {
            version: expected_version + 1,
            ..self.0.clone()
        }))
    }

    pub fn record(&self) -> &FloorPlanRecord {
        &self.0
    }

    pub fn data(&self) -> &FloorPlanData {
        &self.0.data
    }
}

/// With its price in the last list that started, never the one of an earlier list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricedPlan {
    pub floor_plan: FloorPlan,
    pub price: Option<PlanPrice>,
    pub photos_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaRange {
    pub from: Decimal,
    pub to: Decimal,
    pub unit: AreaUnit,
}

/// What is said of a development from its floor plans, never typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overview {
    pub lowest_price_cents: Option<i64>,
    pub has_only_unavailable_plans: bool,
    pub area_range: Option<AreaRange>,
    pub bedrooms_range: Option<(i16, i16)>,
}

impl Overview {
    pub fn of(plans: &[PricedPlan]) -> Self {
        let is_offered =
            |plan: &&PricedPlan| plan.floor_plan.data().availability != Availability::Unavailable;
        let has_price = plans.iter().any(|plan| plan.price.is_some());
        let bedrooms = || {
            plans
                .iter()
                .filter_map(|plan| plan.floor_plan.data().bedrooms)
        };
        Self {
            lowest_price_cents: plans
                .iter()
                .filter(is_offered)
                .filter_map(|plan| plan.price.map(|price| price.price_cents))
                .min(),
            has_only_unavailable_plans: has_price && !plans.iter().any(|plan| is_offered(&plan)),
            area_range: area_range(plans),
            bedrooms_range: bedrooms().min().zip(bedrooms().max()),
        }
    }
}

fn area_range(plans: &[PricedPlan]) -> Option<AreaRange> {
    let areas: Vec<(Decimal, AreaUnit)> = plans
        .iter()
        .filter_map(|plan| {
            let data = plan.floor_plan.data();
            let private = data.private_area.map(|area| (area, AreaUnit::SquareMeter));
            let total = data
                .total_area
                .map(|area| (area, data.category.total_area_unit()));
            private.or(total)
        })
        .collect();
    let (_, unit) = *areas.first()?;
    if areas.iter().any(|(_, other)| *other != unit) {
        return None;
    }
    let sizes = || areas.iter().map(|(area, _)| *area);
    Some(AreaRange {
        from: sizes().min()?,
        to: sizes().max()?,
        unit,
    })
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 12 - 25);

    fn data(name: &str) -> FloorPlanData {
        FloorPlanData {
            name: name.into(),
            category: Category::Apartment,
            private_area: None,
            total_area: None,
            bedrooms: None,
            suites: None,
            bathrooms: None,
            parking_spaces: None,
            rooms: None,
            floors: None,
            private_bathroom: None,
            availability: Availability::Available,
        }
    }

    fn plan(data: FloorPlanData) -> Result<FloorPlan, UseCaseError> {
        FloorPlan::new(Uuid::now_v7(), Uuid::now_v7(), data, TODAY)
    }

    fn priced(area: i64, bedrooms: i16, cents: i64, availability: Availability) -> PricedPlan {
        PricedPlan {
            floor_plan: plan(FloorPlanData {
                private_area: Some(area.into()),
                bedrooms: Some(bedrooms),
                availability,
                ..data("Planta")
            })
            .unwrap(),
            price: Some(PlanPrice {
                price_cents: cents,
                down_payment_cents: None,
                installment_cents: None,
            }),
            photos_count: 0,
        }
    }

    #[test]
    fn the_numbers_of_the_spec() {
        let plans = [
            priced(65, 2, 59_600_000, Availability::Available),
            priced(116, 4, 105_000_000, Availability::FewUnits),
            priced(48, 1, 54_000_000, Availability::Unavailable),
        ];
        let overview = Overview::of(&plans);
        assert_eq!(overview.lowest_price_cents, Some(59_600_000));
        assert!(!overview.has_only_unavailable_plans);
        assert_eq!(overview.bedrooms_range, Some((1, 4)));
        let range = overview.area_range.unwrap();
        assert_eq!((range.from, range.to), (48.into(), 116.into()));

        let overview = Overview::of(&plans[2..]);
        assert_eq!(overview.lowest_price_cents, None);
        assert!(overview.has_only_unavailable_plans);
        let nothing = Overview::of(&[]);
        assert!(!nothing.has_only_unavailable_plans && nothing.area_range.is_none());
    }

    #[test]
    fn square_meters_and_hectares_make_no_range() {
        let of = |category| PricedPlan {
            floor_plan: plan(FloorPlanData {
                category,
                total_area: Some(3.into()),
                ..data("Lote")
            })
            .unwrap(),
            price: None,
            photos_count: 0,
        };
        let lot = of(Category::Lot);
        let farm = of(Category::Farm);
        assert!(area_range(&[lot, farm.clone()]).is_none());
        assert_eq!(area_range(&[farm]).unwrap().unit, AreaUnit::Hectare);
    }

    #[test]
    fn a_field_that_the_category_does_not_have_is_refused_by_its_name() {
        for (field, wrong) in [
            (
                "bedrooms",
                FloorPlanData {
                    category: Category::Lot,
                    bedrooms: Some(2),
                    ..data("Lote")
                },
            ),
            (
                "suites",
                FloorPlanData {
                    bedrooms: Some(1),
                    suites: Some(2),
                    ..data("Planta")
                },
            ),
            (
                "private_area",
                FloorPlanData {
                    private_area: Some(0.into()),
                    ..data("Planta")
                },
            ),
            ("name", data(" ")),
        ] {
            let error = plan(wrong).unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn only_a_check_of_the_availability_renews_its_day() {
        let later = date!(2026 - 12 - 31);
        let first = plan(data("Planta")).unwrap();
        let renamed = first.changed(1, data("Outra"), later).unwrap();
        assert_eq!(renamed.record().checked_on, TODAY);
        let checked = first.checked(1, Availability::Available, later).unwrap();
        assert_eq!(
            (checked.record().checked_on, checked.record().version),
            (later, 2)
        );
        let few = FloorPlanData {
            availability: Availability::FewUnits,
            ..data("Planta")
        };
        let changed = first.changed(1, few, later).unwrap();
        assert_eq!(changed.record().checked_on, later);
        assert_eq!(
            first.touched(2).unwrap_err().status().as_u16(),
            409,
            "an old page"
        );
    }
}
