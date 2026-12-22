use shared_kernel::UseCaseError;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{EntryGroup, Risk, text};

pub type Category = BookRecord<CategoryData>;

#[derive(Clone, PartialEq, Eq)]
pub struct CategoryData {
    pub name: String,
    pub group: EntryGroup,
    pub risk: Option<Risk>,
    pub external_reference: Option<String>,
}

impl BookRecordData for CategoryData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if self.risk.is_some() != self.group.has_risk() {
            return Err(UseCaseError::validation(
                "risk",
                "O risco é obrigatório em Investimento e Resgate e não se aplica aos outros grupos.",
            ));
        }
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            external_reference: text::optional(
                "external_reference",
                self.external_reference.as_deref(),
                text::EXTERNAL_REFERENCE_MAX,
            )?,
            ..self
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn only_an_investment_and_a_redemption_have_a_risk_and_they_always_do() {
        for group in EntryGroup::ALL {
            for risk in [None, Some(Risk::Low)] {
                let data = CategoryData {
                    name: "Categoria".into(),
                    group: *group,
                    risk,
                    external_reference: None,
                };
                let category = Category::new(Uuid::now_v7(), Uuid::now_v7(), data);
                let expected = risk.is_some()
                    == matches!(group, EntryGroup::Investment | EntryGroup::Redemption);
                assert_eq!(category.is_ok(), expected, "{group:?} {risk:?}");
            }
        }
    }
}
