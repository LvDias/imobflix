use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::READ;
use crate::application::repositories::traits::{PropertyFilter, PropertyGroup, PropertyRepository};
use crate::application::scope::{Access, Reach, Scope};
use crate::enterprise::value_objects::{Category, Purpose, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyMeasure {
    ByStatus,
    /// Only the available and the reserved ones, as the list opens.
    ByPurpose,
    /// The same ones as `ByPurpose`.
    ByCategory,
}

/// Which properties are in the numbers, for the card to say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// All of an individual account.
    Account,
    /// All of the agency, for who manages it.
    Agency,
    /// Of the agency, only the ones that the person captures.
    Captured,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PropertyNumbers {
    pub counted: Counted,
    /// The code of the status, of the purpose or of the category, and how many. Each property is in one.
    /// Every status and purpose comes, also with zero; the categories only with something, the most first.
    pub groups: Vec<(&'static str, u64)>,
}

/// The counts of the dashboards, only of the properties that the person sees whole.
pub struct PropertyNumbersUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    is_open_to_agencies: bool,
}

impl PropertyNumbersUseCase {
    pub fn new(
        property_repository: Arc<dyn PropertyRepository>,
        is_open_to_agencies: bool,
    ) -> Self {
        Self {
            property_repository,
            is_open_to_agencies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        measure: PropertyMeasure,
    ) -> Result<PropertyNumbers, UseCaseError> {
        // Before the scope: in an individual account the scope alone opens everything.
        actor.require(READ)?;
        // The routes are closed by a layer that this does not go through.
        if actor.agency_member_id().is_some() && !self.is_open_to_agencies {
            return Err(UseCaseError::NotFound("property"));
        }

        let scope = Scope::from(actor);
        let seen = scope.seen(Access::Everything);
        let counted = match seen.reach {
            Reach::Account => Counted::Account,
            Reach::Agency => Counted::Agency,
            Reach::Captor if scope.captor_id().is_some() => Counted::Captured,
            // Who cannot be a captor sees none whole, and a zero would say that there is none.
            _ => return Err(UseCaseError::Forbidden),
        };
        let (group, statuses) = match measure {
            PropertyMeasure::ByStatus => (PropertyGroup::Status, Status::ALL),
            PropertyMeasure::ByPurpose => (PropertyGroup::Purpose, Status::ON_OFFER),
            PropertyMeasure::ByCategory => (PropertyGroup::Category, Status::ON_OFFER),
        };
        let filter = PropertyFilter::of(statuses);
        let found = self
            .property_repository
            .count_by(seen, &filter, group)
            .await?;
        let count = |key: &'static str| (key, found.get(key).copied().unwrap_or(0));
        let groups = match group {
            PropertyGroup::Status => Status::ALL.iter().map(|it| count(it.as_str())).collect(),
            PropertyGroup::Purpose => Purpose::ALL.iter().map(|it| count(it.as_str())).collect(),
            PropertyGroup::Category => {
                let all = Category::ALL.iter().map(|it| count(it.as_str()));
                let mut some: Vec<_> = all.filter(|(_, count)| *count > 0).collect();
                some.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
                some
            }
        };
        Ok(PropertyNumbers { counted, groups })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::super::{MANAGE, READ_DOCUMENTS, WRITE};
    use super::*;
    use crate::application::usecases::property::changes::PropertyChanges;
    use crate::enterprise::value_objects::BelongsTo;

    const EACH: [PropertyMeasure; 3] = [
        PropertyMeasure::ByStatus,
        PropertyMeasure::ByPurpose,
        PropertyMeasure::ByCategory,
    ];

    #[tokio::test]
    async fn an_individual_account_counts_all_and_asks_the_permission_first() {
        let scene = Scene::new();
        for _ in 0..2 {
            let created = scene.register(&scene.owner, PropertyChanges::default());
            created.await.unwrap();
        }
        let numbers = PropertyNumbersUseCase::new(scene.properties.clone(), false);
        let read =
            async |actor: &Actor, measure: PropertyMeasure| numbers.handle(actor, measure).await;
        let by_status = read(&scene.broker, PropertyMeasure::ByStatus).await;
        let by_status = by_status.unwrap();
        assert_eq!(by_status.counted, Counted::Account);
        assert_eq!(
            by_status.groups,
            [
                ("available", 2),
                ("reserved", 0),
                ("sold", 0),
                ("rented", 0),
                ("off_market", 0)
            ]
        );
        let by_purpose = read(&scene.owner, PropertyMeasure::ByPurpose).await;
        assert_eq!(
            by_purpose.unwrap().groups,
            [("sale", 2), ("rent", 0), ("sale_and_rent", 0)]
        );
        let by_category = read(&scene.owner, PropertyMeasure::ByCategory).await;
        assert_eq!(by_category.unwrap().groups, [("apartment", 2)]);
        let nothing = read(&scene.stranger, PropertyMeasure::ByCategory).await;
        assert!(nothing.unwrap().groups.is_empty());
        for measure in EACH {
            // The scope of an individual account would open everything to them.
            assert_eq!(status(read(&scene.finance, measure).await), 403);
        }
    }

    #[tokio::test]
    async fn an_agency_counts_what_each_one_sees_whole_and_says_which() {
        let scene = Scene::new();
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let manager = [READ, WRITE, MANAGE, READ_DOCUMENTS];
        let ana = scene.in_agency("Ana Inventada", &manager).await;
        let bia = scene.in_agency("Bia Inventada", &broker).await;
        let caio = scene.in_agency("Caio Inventado", &broker).await;
        let assistant = scene.in_agency("Assistente", &[READ, WRITE]).await;
        for (captor, side) in [
            (&bia, BelongsTo::Agency),
            (&bia, BelongsTo::Captor),
            (&caio, BelongsTo::Agency),
        ] {
            scene.register_for(captor, Some(side)).await.unwrap();
        }
        let open = PropertyNumbersUseCase::new(scene.properties.clone(), true);
        let closed = PropertyNumbersUseCase::new(scene.properties.clone(), false);
        for measure in EACH {
            for (who, counted, expected) in [
                (&ana, Counted::Agency, 3),
                (&bia, Counted::Captured, 2),
                // Not the one of Bia, which the list shows him without the owner.
                (&caio, Counted::Captured, 1),
            ] {
                let numbers = open.handle(who, measure).await.unwrap();
                let total: u64 = numbers.groups.iter().map(|(_, count)| count).sum();
                assert_eq!((numbers.counted, total), (counted, expected), "{measure:?}");
                assert_eq!(status(closed.handle(who, measure).await), 404);
            }
            assert_eq!(status(open.handle(&assistant, measure).await), 403);
        }
    }
}
