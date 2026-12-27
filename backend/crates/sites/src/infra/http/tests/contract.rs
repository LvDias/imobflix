use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use time::macros::{date, datetime};
use utoipa::OpenApi;
use uuid::Uuid;

use super::super::ApiDoc;
use super::super::listing::{PhotoPlace, SiteListingDto};
use super::super::panel_listing::SaveMySiteListingBody;
use crate::application::ports::{
    AreaUnit, Category, Guarantee, ImageSize, ListingCard, RentTerms, SaleTerms, SiteListing,
    SitePhoto,
};
use crate::enterprise::value_objects::listing_code::slug;

fn card(sale: Option<SaleTerms>, rent: Option<RentTerms>) -> ListingCard {
    ListingCard {
        property_id: Uuid::now_v7(),
        code_number: 42,
        title: "Apartamento de 3 quartos, Setor Exemplo".into(),
        category: Category::Apartment,
        state: "GO".into(),
        city: "Goiânia".into(),
        district: "Setor Exemplo".into(),
        is_reserved: false,
        sale,
        rent,
        private_area: Some(Decimal::new(8250, 2)),
        total_area: None,
        area_unit: AreaUnit::SquareMeter,
        bedrooms: Some(3),
        suites: None,
        bathrooms: None,
        parking_spaces: Some(2),
        cover: photo(),
    }
}

fn photo() -> SitePhoto {
    SitePhoto {
        public_key: Uuid::nil(),
        caption: None,
        sizes: vec![ImageSize {
            width: 320,
            height: 240,
        }],
    }
}

fn shown(card: ListingCard, place: PhotoPlace) -> Value {
    let listing = SiteListing {
        card,
        description: None,
        condominium_fee_cents: None,
        property_tax: None,
        rooms: None,
        floors: None,
        built_in: None,
        furnished: None,
        private_bathroom: None,
        photos: vec![photo()],
        published_at: datetime!(2026-12-26 12:00 UTC),
        changed_at: datetime!(2026-12-26 12:00 UTC),
    };
    serde_json::to_value(SiteListingDto::new(listing, Vec::new(), place)).unwrap()
}

fn sale() -> Option<SaleTerms> {
    Some(SaleTerms {
        price_cents: 65_000_000,
        accepts_financing: true,
        accepts_exchange: false,
    })
}

fn rent() -> Option<RentTerms> {
    Some(RentTerms {
        rent_cents: 250_000,
        guarantees: vec![Guarantee::RentInsurance],
        available_from: Some(date!(2027 - 01 - 15)),
    })
}

/// The fields of a schema, each with whether it may be null.
fn fields_of(name: &str) -> BTreeMap<String, bool> {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let schema = |name: &str| doc["components"]["schemas"][name].clone();
    let parts = schema(name)["allOf"].as_array().unwrap().clone();
    let parts = parts.into_iter().map(|part| match part["$ref"].as_str() {
        Some(address) => schema(address.rsplit('/').next().unwrap()),
        None => part,
    });
    let properties = parts.flat_map(|part| part["properties"].as_object().unwrap().clone());
    let is_nullable = |field: &Value| {
        let null = json!("null");
        let kinds = field["type"].as_array();
        let choices = field["oneOf"].as_array();
        kinds.is_some_and(|kinds| kinds.contains(&null))
            || choices.is_some_and(|choices| choices.iter().any(|choice| choice["type"] == null))
    };
    properties
        .map(|(name, field)| (name, is_nullable(&field)))
        .collect()
}

#[test]
fn the_preview_has_the_fields_of_the_public_page_and_three_of_them_may_be_missing() {
    let public = fields_of("SiteDto");
    let preview = fields_of("SitePreviewDto");
    assert!(public.keys().eq(preview.keys()));
    let differ = public.keys().filter(|name| public[*name] != preview[*name]);
    assert_eq!(differ.collect::<Vec<_>>(), ["address", "creci", "name"]);
    for name in ["address", "creci", "name"] {
        assert_eq!((public[name], preview[name]), (false, true), "{name}");
    }
}

#[test]
fn a_listing_has_only_these_fields() {
    let both = shown(card(sale(), rent()), PhotoPlace::Public);
    let mut names: Vec<&str> = both
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "area_unit",
            "bathrooms",
            "bedrooms",
            "built_in",
            "category",
            "changed_at",
            "city",
            "code",
            "condominium_fee_cents",
            "cover",
            "description",
            "district",
            "floors",
            "furnished",
            "is_reserved",
            "parking_spaces",
            "photos",
            "private_area",
            "private_bathroom",
            "property_tax",
            "published_at",
            "rent",
            "rooms",
            "sale",
            "similar",
            "slug",
            "state",
            "suites",
            "title",
            "total_area",
        ]
    );
    assert_eq!(both["code"], "IM-0042");
    assert_eq!(both["private_area"], "82.5");
}

#[test]
fn sale_and_rent_come_apart_and_the_closed_one_is_null() {
    let of_sale =
        json!({ "price_cents": 65_000_000, "accepts_financing": true, "accepts_exchange": false });
    let of_rent = json!({
        "rent_cents": 250_000, "guarantees": ["rent_insurance"], "available_from": "2027-01-15"
    });
    for (card, expected) in [
        (card(sale(), rent()), (&of_sale, &of_rent)),
        (card(sale(), None), (&of_sale, &Value::Null)),
        (card(None, rent()), (&Value::Null, &of_rent)),
    ] {
        let listing = shown(card, PhotoPlace::Public);
        assert_eq!((&listing["sale"], &listing["rent"]), expected);
    }
}

#[test]
fn the_photos_of_the_preview_are_read_by_the_route_of_who_is_signed_in() {
    let nil = Uuid::nil();
    for (place, url) in [
        (
            PhotoPlace::Public,
            format!("/api/public/site-photos/{nil}/320"),
        ),
        (
            PhotoPlace::Preview,
            format!("/api/site/preview/photos/{nil}/320"),
        ),
    ] {
        let listing = shown(card(sale(), None), place);
        assert_eq!(listing["cover"]["images"][0]["url"], url);
        assert_eq!(listing["photos"][0]["images"][0]["url"], url);
    }
}

#[test]
fn the_address_of_a_property_has_no_accents_and_ends_with_the_code() {
    for (title, expected) in [
        (
            "Apartamento de 3 quartos, Setor Bueno",
            "apartamento-de-3-quartos-setor-bueno-im-0042",
        ),
        (
            "  CHÁCARA à venda — Goiânia (GO)! ",
            "chacara-a-venda-goiania-go-im-0042",
        ),
        ("Casa/Sobrado <b>", "casa-sobrado-b-im-0042"),
        ("🏠", "im-0042"),
        ("", "im-0042"),
    ] {
        assert_eq!(slug(title, 42), expected);
    }
    assert_eq!(slug("Casa", 12_345), "casa-im-12345");
}

#[test]
fn a_saved_listing_has_to_say_its_title_and_description_even_when_empty() {
    let whole = json!({
        "version": 0, "source_hash": "x", "title": null, "description": null, "photos": [], "is_checked": true
    });
    let id = Uuid::now_v7();
    let body: SaveMySiteListingBody = serde_json::from_value(whole.clone()).unwrap();
    let request = body.request(id);
    assert_eq!((request.property_id, request.title), (id, None));
    assert!(request.is_checked && !request.accepts_findings);
    assert!(!request.keeps_new_photos && request.seen_photo_ids.is_empty());

    for field in [
        "version",
        "source_hash",
        "title",
        "description",
        "photos",
        "is_checked",
    ] {
        let mut without = whole.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<SaveMySiteListingBody>(without).is_err(),
            "{field}"
        );
    }
}
