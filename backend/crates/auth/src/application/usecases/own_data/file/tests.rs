use std::io::Read;

use time::macros::datetime;
use zip::ZipArchive;

use super::*;
use crate::enterprise::entities::{PersonEventKind, ProfileData, Registration};

const NOW: OffsetDateTime = datetime!(2026-12-25 17:05 UTC);

fn data(name: &str) -> OwnData {
    OwnData {
        registration: OwnRegistration {
            name: name.into(),
            email: "ana@example.com".into(),
            email_verified_at: Some(NOW),
            phone: "+5562900000001".into(),
            phone_verified_at: None,
            created_at: NOW,
            marketing_consent: None,
            marketing_revoked_at: None,
        },
        accounts: Vec::new(),
        left_accounts: Vec::new(),
        terms_acceptances: Vec::new(),
        rule_acceptances: Vec::new(),
        contact_changes: Vec::new(),
        sessions: Vec::new(),
        events: PersonEventKind::ALL
            .map(|kind| PersonEvent::new(kind, Uuid::nil(), None, NOW))
            .to_vec(),
    }
}

fn read(name: &str) -> (String, Value) {
    let registration = Registration {
        name: name.into(),
        holder_document: None,
    };
    let profile = Profile::restore(registration, ProfileData::default());
    let images = Images {
        photo: StoredImage::Found {
            key: "profiles/a.<b>".into(),
            bytes: b"photo".to_vec(),
        },
        creci_card: StoredImage::NotSent,
    };
    let archive = build(&data(name), &profile, images, Uuid::nil(), NOW).unwrap();
    let mut archive = ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut text = |file: &str| {
        let mut text = String::new();
        let mut file = archive.by_name(file).unwrap();
        file.read_to_string(&mut text).unwrap();
        text
    };
    assert_eq!(text("foto.bin"), "photo");
    let page = text("meus-dados.html");
    (page, serde_json::from_str(&text("dados.json")).unwrap())
}

#[test]
fn what_the_person_typed_never_becomes_part_of_the_page() {
    let name = "<script>alert(\"a\")</script> & 'Ana'";

    let (page, json) = read(name);

    assert!(!page.contains("<script"));
    assert!(page.contains(
        "<dd>&lt;script&gt;alert(&quot;a&quot;)&lt;/script&gt; &amp; &#39;Ana&#39;</dd>"
    ));
    assert_eq!(json["registration"]["name"], name);
}

#[test]
fn the_page_says_in_words_and_local_time_what_the_json_says_in_codes() {
    let (page, json) = read("Ana Inventada");

    assert_eq!(json["generated_at"], "2026-12-25T17:05:00Z");
    assert_eq!(json["registration"]["created_at"], "2026-12-25T17:05:00Z");
    assert_eq!(json["registration"]["phone_verified_at"], Value::Null);
    assert_eq!(json["accounts"], json!([]));
    assert!(page.contains("Cópia feita em 25/12/2026 às 14:05, no horário de Brasília."));
    assert!(page.contains("<dt>Celular confirmado em</dt><dd>Não informado</dd>"));
    assert!(page.contains("<h2>Sessões ativas</h2>\n<p>Nada registrado.</p>"));
    assert!(page.contains("<dt>Foto</dt><dd>No arquivo foto.bin, nesta pasta</dd>"));
    let events = json["security_events"].as_array().unwrap();
    assert_eq!(events.len(), PersonEventKind::ALL.len());
    for (event, kind) in events.iter().zip(PersonEventKind::ALL) {
        assert_eq!(event["event"], kind.as_str());
        assert!(!page.contains(kind.as_str()), "{kind:?}");
    }
}
