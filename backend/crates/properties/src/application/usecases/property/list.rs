use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{ListedProperty, PropertyDesk, READ};
use crate::application::repositories::traits::{PropertyFilter, PropertySort};
use crate::application::scope::{Access, Scope};
use crate::enterprise::value_objects::{BelongsTo, text};

/// Whose the property is, in an agency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideFilter {
    Agency,
    /// Of any captor.
    Captors,
    /// The ones the person is the captor of, of either side.
    Mine,
}

pub fn code_number(text: &str) -> Option<i32> {
    let text = text.to_lowercase();
    let number = text.strip_prefix("im").unwrap_or(&text);
    number.trim_start_matches(['-', ' ']).parse().ok()
}

/// What the filters of the properties and of the developments have in common.
pub fn check_ranges(
    [price_from, price_to]: [Option<i64>; 2],
    bedrooms_from: Option<i16>,
    [state, city, district]: [&Option<String>; 3],
) -> Result<(), UseCaseError> {
    if let (Some(from), Some(to)) = (price_from, price_to)
        && to < from
    {
        return Err(UseCaseError::validation(
            "price_to",
            "O preço final deve ser igual ou maior que o inicial.",
        ));
    }
    if bedrooms_from.is_some_and(|bedrooms| !(1..=5).contains(&bedrooms)) {
        return Err(UseCaseError::validation(
            "bedrooms_from",
            "Escolha de 1 a 5 quartos.",
        ));
    }
    for (whole, part, field, message) in [
        (state, city, "state", "Escolha o estado da cidade."),
        (city, district, "city", "Escolha a cidade do bairro."),
    ] {
        if part.is_some() && whole.is_none() {
            return Err(UseCaseError::validation(field, message));
        }
    }
    Ok(())
}

fn checked(filter: PropertyFilter) -> Result<PropertyFilter, UseCaseError> {
    let filter = PropertyFilter {
        text: text::line("text", filter.text, text::TITLE)?,
        state: text::state(filter.state)?,
        city: text::line("city", filter.city, text::SHORT)?,
        district: text::line("district", filter.district, text::SHORT)?,
        ..filter
    };
    let by_price = filter.price_from.is_some()
        || filter.price_to.is_some()
        || matches!(
            filter.sort,
            PropertySort::PriceAsc | PropertySort::PriceDesc
        );
    if by_price && filter.purpose.is_none() {
        return Err(UseCaseError::validation(
            "purpose",
            "Escolha venda ou locação para usar o preço.",
        ));
    }
    check_ranges(
        [filter.price_from, filter.price_to],
        filter.bedrooms_from,
        [&filter.state, &filter.city, &filter.district],
    )?;
    Ok(PropertyFilter {
        code_number: filter.text.as_deref().and_then(code_number),
        ..filter
    })
}

pub struct ListPropertiesRequest {
    pub page: PageRequest,
    pub filter: PropertyFilter,
    pub side: Option<SideFilter>,
}

pub struct ListPropertiesResponse {
    pub data: Vec<ListedProperty>,
    pub meta: PageMeta,
}

pub struct ListPropertiesUseCase {
    desk: PropertyDesk,
}

impl ListPropertiesUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertiesRequest,
    ) -> Result<ListPropertiesResponse, UseCaseError> {
        actor.require(READ)?;

        let scope = Scope::from(actor);
        let mut filter = checked(request.filter)?;
        // Who is not told of these finds none, whether or not there is one.
        let is_for_managers = filter.may_be_repeated || filter.without_captor;
        if is_for_managers && !scope.manages() {
            return Ok(ListPropertiesResponse {
                data: Vec::new(),
                meta: request.page.meta(0),
            });
        }
        match request.side {
            Some(SideFilter::Agency) => filter.belongs_to = Some(BelongsTo::Agency),
            Some(SideFilter::Captors) => filter.belongs_to = Some(BelongsTo::Captor),
            // Who cannot be a captor has none.
            Some(SideFilter::Mine) => filter
                .captor_member_ids
                .push(scope.captor_id().unwrap_or(Uuid::nil())),
            None => {}
        }
        // The overview says nothing of the authorization, so neither does its filter.
        let at_least = match filter.authorization {
            Some(_) => Access::Everything,
            None => Access::Overview,
        };
        let seen = scope.seen(at_least);
        let (data, total) = self
            .desk
            .property_repository
            .list(seen, &filter, request.page)
            .await?;
        Ok(ListPropertiesResponse {
            data: self.desk.listed(actor, data).await?,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::WRITE;
    use super::super::changes::PropertyChanges;
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::enterprise::value_objects::{PriceKind, Status};

    pub fn filter() -> PropertyFilter {
        PropertyFilter {
            text: None,
            owner_ids: vec![],
            code_number: None,
            purpose: None,
            statuses: vec![Status::Available, Status::Reserved],
            category: None,
            state: None,
            city: None,
            district: None,
            price_from: None,
            price_to: None,
            bedrooms_from: None,
            without_anonymized: false,
            authorization: None,
            belongs_to: None,
            captor_member_ids: vec![],
            may_be_repeated: false,
            without_captor: false,
            new_arrivals: false,
            sort: PropertySort::Updated,
        }
    }

    #[tokio::test]
    async fn lists_the_newest_first_only_of_the_account() {
        let scene = Scene::new();
        for _ in 0..3 {
            let created = scene.register(&scene.owner, PropertyChanges::default());
            created.await.unwrap();
        }
        let use_case = ListPropertiesUseCase::new(scene.desk());
        let list = async |actor: &Actor| {
            let request = ListPropertiesRequest {
                page: PageRequest::new(Some(2), Some(2)).unwrap(),
                filter: filter(),
                side: None,
            };
            use_case.handle(actor, request).await
        };
        let listed = list(&scene.broker).await.unwrap();
        assert_eq!((listed.data.len(), listed.meta.total), (1, 3));
        assert_eq!(listed.data[0].stored.property.code(), "IM-0001");
        assert_eq!(list(&scene.stranger).await.unwrap().meta.total, 0);
        assert_eq!(status(list(&scene.finance).await), 403);
    }

    #[tokio::test]
    async fn the_side_and_the_captor_find_only_among_what_the_person_sees() {
        use crate::application::usecases::property::READ_DOCUMENTS;
        let scene = Scene::new();
        let [bia, caio] = ["Bia Inventada", "Caio Inventado"];
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let bia = scene.in_agency(bia, &broker).await;
        let caio = scene.in_agency(caio, &broker).await;
        let assistant = scene.in_agency("Assistente", &[READ, WRITE]).await;
        for (captor, side) in [
            (&bia, BelongsTo::Agency),
            (&bia, BelongsTo::Captor),
            (&caio, BelongsTo::Agency),
            (&caio, BelongsTo::Captor),
        ] {
            scene.register_for(captor, Some(side)).await.unwrap();
        }
        let use_case = ListPropertiesUseCase::new(scene.desk());
        let found = async |who: &Actor, side, captor: Option<&Actor>| {
            let captor = captor.and_then(Actor::agency_member_id);
            let request = ListPropertiesRequest {
                page: PageRequest::default(),
                filter: PropertyFilter {
                    captor_member_ids: captor.into_iter().collect(),
                    ..filter()
                },
                side,
            };
            let listed = use_case.handle(who, request).await.unwrap();
            assert_eq!(listed.data.len() as u64, listed.meta.total);
            let mut lines = listed.data;
            lines.sort_by_key(|line| line.stored.property.record().code_number);
            let lines = lines.into_iter().map(|line| {
                let listing = line.listing.unwrap();
                let code = line.stored.property.record().code_number;
                assert_eq!(listing.can_edit, listing.sees_everything);
                assert_eq!(listing.sees_everything, listing.is_captor);
                (code, listing.captor.unwrap(), listing.is_captor)
            });
            lines.collect::<Vec<_>>()
        };
        let line = |(code, captor, is_captor): (i32, &str, bool)| (code, captor.into(), is_captor);
        let mine = [(1, "Bia Inventada", true), (2, "Bia Inventada", true)].map(line);
        let of_caio = [(3, "Caio Inventado", false)].map(line);
        let (agency, captors) = (Some(SideFilter::Agency), Some(SideFilter::Captors));
        for (side, captor, expected) in [
            (None, None, [&mine[..], &of_caio].concat()),
            (agency, None, vec![mine[0].clone(), of_caio[0].clone()]),
            (captors, None, vec![mine[1].clone()]),
            (Some(SideFilter::Mine), None, mine.to_vec()),
            (None, Some(&caio), of_caio.to_vec()),
            // The one Caio authorized for himself is told as if he had none.
            (captors, Some(&caio), vec![]),
            (Some(SideFilter::Mine), Some(&caio), vec![]),
        ] {
            assert_eq!(found(&bia, side, captor).await, expected, "{side:?}");
        }
        let mine = found(&assistant, Some(SideFilter::Mine), None).await;
        assert!(mine.is_empty());
    }

    #[test]
    fn prices_need_a_purpose_and_a_range_in_order() {
        let field = |filter| {
            let refused = checked(filter).err();
            refused.and_then(|error| error.body().error.field)
        };
        assert_eq!(field(filter()), None);
        for sort in [PropertySort::PriceAsc, PropertySort::PriceDesc] {
            let by_price = PropertyFilter { sort, ..filter() };
            assert_eq!(field(by_price).as_deref(), Some("purpose"));
        }
        let from_100 = PropertyFilter {
            price_from: Some(100),
            ..filter()
        };
        assert_eq!(field(from_100.clone()).as_deref(), Some("purpose"));
        let of_sale = PropertyFilter {
            purpose: Some(PriceKind::Sale),
            ..from_100
        };
        for (price_to, expected) in [(100, None), (99, Some("price_to"))] {
            let range = PropertyFilter {
                price_to: Some(price_to),
                ..of_sale.clone()
            };
            assert_eq!(field(range).as_deref(), expected);
        }
        for bedrooms in [0, 6] {
            let range = PropertyFilter {
                bedrooms_from: Some(bedrooms),
                ..filter()
            };
            assert_eq!(field(range).as_deref(), Some("bedrooms_from"));
        }
    }

    #[test]
    fn a_code_is_found_with_or_without_its_zeros() {
        for (typed, expected) in [
            ("IM-0042", Some(42)),
            ("im-42", Some(42)),
            ("im 42", Some(42)),
            (" 42 ", Some(42)),
            ("Bueno 42", None),
        ] {
            let by_text = PropertyFilter {
                text: Some(typed.into()),
                ..filter()
            };
            assert_eq!(checked(by_text).unwrap().code_number, expected, "{typed}");
        }
    }

    #[test]
    fn a_city_needs_its_state_and_a_district_its_city() {
        let text = |value: &str| Some(value.to_string());
        for (state, city, district, expected) in [
            (text("GO"), text("Goiânia"), text("Centro"), None),
            (None, text("Goiânia"), None, Some("state")),
            (text("GO"), None, text("Centro"), Some("city")),
        ] {
            let refused = checked(PropertyFilter {
                state,
                city,
                district,
                ..filter()
            });
            let field = refused.err().and_then(|error| error.body().error.field);
            assert_eq!(field.as_deref(), expected);
        }
    }

    #[test]
    fn a_place_is_cleaned_before_it_reaches_the_database() {
        let text = |value: &str| Some(value.to_string());
        let place = |state: &str, city: &str, district: &str| {
            let filter = PropertyFilter {
                state: text(state),
                city: text(city),
                district: text(district),
                ..filter()
            };
            let place = checked(filter).map(|kept| [kept.state, kept.city, kept.district]);
            place.map_err(|error| error.body().error.field.unwrap())
        };
        assert_eq!(
            place(" go ", " Goiânia ", " "),
            Ok([text("GO"), text("Goiânia"), None])
        );
        assert_eq!(place("", " ", ""), Ok([None, None, None]));
        for (state, city, district, field) in [
            ("XX", "", "", "state"),
            ("GO", "a\0", "", "city"),
            ("GO", "Goiânia", "a\0", "district"),
        ] {
            assert_eq!(place(state, city, district), Err(field.to_string()));
        }
    }
}
