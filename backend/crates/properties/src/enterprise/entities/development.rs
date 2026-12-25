use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use crate::enterprise::value_objects::{Category, DevelopmentSection, Works, text};

const LIST_LIMIT: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevelopmentData {
    pub name: String,
    pub developer_name: String,
    pub category: Category,
    pub works: Option<Works>,
    /// The first day of the month.
    pub delivery_month: Option<Date>,
    pub registration_number: Option<String>,
    pub differentials: Vec<String>,
    pub state: String,
    pub city: String,
    pub district: String,
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub reference_points: Vec<String>,
    pub description: Option<String>,
    pub private_notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevelopmentMissing {
    FloorPlans,
    PriceList,
    Registration,
    Works,
    Delivery,
    Address,
    Photos,
    Description,
}

fn lines(field: &str, values: Vec<String>, message: &str) -> Result<Vec<String>, UseCaseError> {
    if values.len() > LIST_LIMIT {
        return Err(UseCaseError::validation(field, message));
    }
    values
        .into_iter()
        .map(|value| text::line(field, Some(value), text::SHORT))
        .filter_map(Result::transpose)
        .collect()
}

pub fn developer_name(field: &str, value: String) -> Result<String, UseCaseError> {
    text::required(field, value, text::SHORT, "Informe a construtora.")
}

impl DevelopmentData {
    pub fn new(
        name: String,
        developer_name: String,
        category: Category,
        place: [String; 3],
    ) -> Self {
        let [state, city, district] = place;
        Self {
            name,
            developer_name,
            category,
            works: None,
            delivery_month: None,
            registration_number: None,
            differentials: Vec::new(),
            state,
            city,
            district,
            zip_code: None,
            street: None,
            number: None,
            complement: None,
            reference_points: Vec::new(),
            description: None,
            private_notes: None,
        }
    }

    fn checked(self) -> Result<Self, UseCaseError> {
        let year = self.delivery_month.map(Date::year);
        if year.is_some_and(|year| !(2000..=2100).contains(&year)) {
            return Err(UseCaseError::validation(
                "delivery_month",
                "Informe um mês válido.",
            ));
        }
        Ok(Self {
            name: text::required(
                "name",
                self.name,
                text::TITLE,
                "Informe o nome do empreendimento.",
            )?,
            developer_name: developer_name("developer_name", self.developer_name)?,
            registration_number: text::line(
                "registration_number",
                self.registration_number,
                text::SHORT,
            )?,
            differentials: lines(
                "differentials",
                self.differentials,
                "Informe até 3 diferenciais.",
            )?,
            state: text::state(Some(self.state))?
                .ok_or_else(|| UseCaseError::validation("state", "Escolha o estado."))?,
            city: text::required("city", self.city, text::SHORT, "Informe a cidade.")?,
            district: text::required("district", self.district, text::SHORT, "Informe o bairro.")?,
            zip_code: text::zip_code(self.zip_code)?,
            street: text::line("street", self.street, 200)?,
            number: text::line("number", self.number, text::NUMBER)?,
            complement: text::line("complement", self.complement, text::COMPLEMENT)?,
            reference_points: lines(
                "reference_points",
                self.reference_points,
                "Informe até 3 pontos de referência.",
            )?,
            description: text::paragraph("description", self.description, 5_000)?,
            private_notes: text::paragraph("private_notes", self.private_notes, 2_000)?,
            ..self
        })
    }

    pub fn changed_sections(&self, after: &Self) -> Vec<DevelopmentSection> {
        let data = |data: &Self| {
            (
                [&data.name, &data.developer_name].map(Clone::clone),
                (data.category, data.works, data.delivery_month),
                data.registration_number.clone(),
                data.differentials.clone(),
            )
        };
        let location = |data: &Self| {
            (
                [&data.state, &data.city, &data.district].map(Clone::clone),
                [&data.zip_code, &data.street, &data.number, &data.complement].map(Clone::clone),
                data.reference_points.clone(),
            )
        };
        [
            (DevelopmentSection::Data, data(self) != data(after)),
            (
                DevelopmentSection::Location,
                location(self) != location(after),
            ),
            (
                DevelopmentSection::Description,
                self.description != after.description,
            ),
            (
                DevelopmentSection::PrivateNotes,
                self.private_notes != after.private_notes,
            ),
        ]
        .into_iter()
        .filter_map(|(section, is_changed)| is_changed.then_some(section))
        .collect()
    }

    /// The month went by, and nobody said that it is ready.
    pub fn is_delivery_overdue(&self, today: Date) -> bool {
        let month = |day: Date| (day.year(), u8::from(day.month()));
        self.works != Some(Works::Ready)
            && self
                .delivery_month
                .is_some_and(|delivery| month(delivery) < month(today))
    }

    pub fn missing(&self, has_floor_plans: bool, has_price_list: bool) -> Vec<DevelopmentMissing> {
        [
            (DevelopmentMissing::FloorPlans, !has_floor_plans),
            (DevelopmentMissing::PriceList, !has_price_list),
            (
                DevelopmentMissing::Registration,
                self.registration_number.is_none(),
            ),
            (DevelopmentMissing::Works, self.works.is_none()),
            (DevelopmentMissing::Delivery, self.delivery_month.is_none()),
            (
                DevelopmentMissing::Address,
                self.zip_code.is_none() || self.number.is_none(),
            ),
            // shortcut: there are no photos yet, their slice brings the count here
            (DevelopmentMissing::Photos, true),
            (DevelopmentMissing::Description, self.description.is_none()),
        ]
        .into_iter()
        .filter_map(|(missing, is_missing)| is_missing.then_some(missing))
        .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevelopmentRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub registered_by_member_id: Uuid,
    pub version: i64,
    pub catalog_version: i64,
    pub data: DevelopmentData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Development(DevelopmentRecord);

impl Development {
    pub fn new(
        workspace_id: Uuid,
        registered_by_member_id: Uuid,
        data: DevelopmentData,
    ) -> Result<Self, UseCaseError> {
        Ok(Self(DevelopmentRecord {
            id: Uuid::now_v7(),
            workspace_id,
            registered_by_member_id,
            version: 1,
            catalog_version: 1,
            data: data.checked()?,
        }))
    }

    pub fn restore(record: DevelopmentRecord) -> Self {
        Self(record)
    }

    pub fn changed(
        &self,
        expected_version: i64,
        data: DevelopmentData,
    ) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        let data = data.checked()?;
        Ok(Self(DevelopmentRecord { data, ..next.0 }))
    }

    pub fn by_developer(mut self, name: String) -> Self {
        self.0.data.developer_name = name;
        self
    }

    pub fn touched(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        if self.0.version != expected_version {
            return Err(UseCaseError::Conflict("development".into()));
        }
        Ok(Self(DevelopmentRecord {
            version: expected_version + 1,
            ..self.0.clone()
        }))
    }

    pub fn record(&self) -> &DevelopmentRecord {
        &self.0
    }

    pub fn data(&self) -> &DevelopmentData {
        &self.0.data
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Developer {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub version: i64,
    pub name: String,
    /// Without the removed ones.
    pub developments_count: i64,
}

impl Developer {
    pub fn renamed(&self, expected_version: i64, name: String) -> Result<Self, UseCaseError> {
        if self.version != expected_version {
            return Err(UseCaseError::Conflict("developer".into()));
        }
        Ok(Self {
            version: expected_version + 1,
            name: developer_name("name", name)?,
            ..self.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::test_support::tower;

    fn field(data: DevelopmentData) -> Option<String> {
        let refused = Development::new(Uuid::now_v7(), Uuid::now_v7(), data);
        refused.err().and_then(|error| error.body().error.field)
    }

    #[test]
    fn six_fields_are_enough_and_each_wrong_one_is_named() {
        assert_eq!(field(tower()), None);
        let four = || vec!["Piscina".to_string(); 4];
        for (name, data) in [
            (
                "name",
                DevelopmentData {
                    name: " ".into(),
                    ..tower()
                },
            ),
            (
                "developer_name",
                DevelopmentData {
                    developer_name: "x".repeat(121),
                    ..tower()
                },
            ),
            (
                "state",
                DevelopmentData {
                    state: "XX".into(),
                    ..tower()
                },
            ),
            (
                "differentials",
                DevelopmentData {
                    differentials: four(),
                    ..tower()
                },
            ),
            (
                "reference_points",
                DevelopmentData {
                    reference_points: four(),
                    ..tower()
                },
            ),
            (
                "delivery_month",
                DevelopmentData {
                    delivery_month: Some(date!(1999 - 01 - 01)),
                    ..tower()
                },
            ),
        ] {
            assert_eq!(field(data).as_deref(), Some(name));
        }
    }

    #[test]
    fn the_delivery_is_overdue_only_after_its_month_and_while_not_ready() {
        let due = |works| DevelopmentData {
            delivery_month: Some(date!(2026 - 12 - 01)),
            works,
            ..tower()
        };
        assert!(!due(None).is_delivery_overdue(date!(2026 - 12 - 31)));
        assert!(due(None).is_delivery_overdue(date!(2027 - 01 - 01)));
        assert!(!due(Some(Works::Ready)).is_delivery_overdue(date!(2027 - 01 - 01)));
        assert!(!tower().is_delivery_overdue(date!(2027 - 01 - 01)));
    }
}
