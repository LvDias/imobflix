use std::io::Read;

use time::macros::datetime;
use zip::ZipArchive;

use super::*;
use crate::enterprise::entities::{
    BankDetails, Contact, Creci, Identification, PersonEventKind, Presentation, ProfileData,
    Registration, ServiceArea, SocialLink,
};
use crate::enterprise::value_objects::{
    AccountType, CreciStatus, CreciType, DocumentType, PixKey, ProfileStep,
};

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
        dashboards: Vec::new(),
        of_other_modules: Vec::new(),
    }
}

fn read(name: &str) -> (String, Value) {
    read_profile(name, ProfileData::default())
}

fn read_profile(name: &str, data_of_profile: ProfileData) -> (String, Value) {
    let registration = Registration {
        name: name.into(),
        holder_document: None,
    };
    let profile = Profile::restore(registration, data_of_profile);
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

fn full_profile() -> ProfileData {
    let own = |value: &str| Some(value.to_string());
    let mut data = ProfileData {
        identification: Identification {
            full_name: own("Nome próprio"),
            professional_name: own("Nome profissional próprio"),
            document: Some(Document::parse(DocumentType::Cpf, "52998224725").unwrap()),
        },
        creci: Creci {
            number: own("E-123"),
            state: own("GO"),
            creci_type: Some(CreciType::Secondary),
            status: Some(CreciStatus::Suspended),
            agency: own("Imobiliária própria"),
            position: own("Cargo próprio"),
        },
        contact: Contact {
            zip_code: own("74000001"),
            street: own("Rua própria"),
            number: own("42-B"),
            complement: own("Sala própria"),
            district: own("Bairro próprio"),
            city: own("Cidade própria"),
            state: own("SP"),
            phones: vec!["+5562900000011".into(), "+5562900000012".into()],
            website: own("https://ana.example.com"),
            social_links: vec![SocialLink {
                network: "instagram".into(),
                address: "@ana.propria".into(),
            }],
        },
        service_area: ServiceArea {
            cities: vec!["Cidade atendida".into()],
            neighborhoods: vec!["Bairro atendido".into()],
            specialties: vec!["Especialidade própria".into()],
        },
        presentation: Presentation {
            presentation: own("Apresentação própria"),
            languages: vec!["Idioma próprio".into()],
            experience: own("Experiência própria"),
        },
        bank_details: BankDetails {
            bank_name: own("Banco próprio"),
            branch: own("0001-2"),
            account: own("98765-4"),
            account_type: Some(AccountType::Savings),
            pix_key: Some(PixKey::parse("email", "pix@example.com").unwrap()),
        },
        ..ProfileData::default()
    };
    data.versions = [1; ProfileStep::ALL.len()];
    data
}

#[test]
fn each_field_of_the_profile_is_in_its_place_in_the_json_and_on_the_page() {
    let (page, json) = read_profile("Ana Inventada", full_profile());

    let image = "No arquivo foto.bin, nesta pasta";
    let phones = json!(["+5562900000011", "+5562900000012"]);
    let expected = [
        (
            "full_name",
            json!("Nome próprio"),
            "Nome completo",
            "Nome próprio",
        ),
        (
            "professional_name",
            json!("Nome profissional próprio"),
            "Nome profissional",
            "Nome profissional próprio",
        ),
        ("document_type", json!("cpf"), "Tipo de documento", "CPF"),
        (
            "document",
            json!("52998224725"),
            "CPF ou CNPJ",
            "52998224725",
        ),
        ("photo", json!("foto.bin"), "Foto", image),
        ("creci_number", json!("E-123"), "Número do CRECI", "E-123"),
        ("creci_state", json!("GO"), "Estado do CRECI", "GO"),
        (
            "creci_type",
            json!("secondary"),
            "Tipo do CRECI",
            "Secundária",
        ),
        (
            "creci_status",
            json!("suspended"),
            "Situação do CRECI",
            "Suspenso",
        ),
        (
            "creci_agency",
            json!("Imobiliária própria"),
            "Imobiliária",
            "Imobiliária própria",
        ),
        (
            "creci_position",
            json!("Cargo próprio"),
            "Cargo",
            "Cargo próprio",
        ),
        (
            "creci_card",
            Value::Null,
            "Carteira do CRECI",
            "Não enviada",
        ),
        ("zip_code", json!("74000001"), "CEP", "74000001"),
        ("street", json!("Rua própria"), "Rua", "Rua própria"),
        ("street_number", json!("42-B"), "Número", "42-B"),
        (
            "complement",
            json!("Sala própria"),
            "Complemento",
            "Sala própria",
        ),
        (
            "district",
            json!("Bairro próprio"),
            "Bairro",
            "Bairro próprio",
        ),
        ("city", json!("Cidade própria"), "Cidade", "Cidade própria"),
        ("state", json!("SP"), "Estado", "SP"),
        (
            "phones",
            phones,
            "Telefones",
            "+5562900000011, +5562900000012",
        ),
        (
            "website",
            json!("https://ana.example.com"),
            "Site",
            "https://ana.example.com",
        ),
        (
            "social_links",
            json!(["instagram: @ana.propria"]),
            "Redes sociais",
            "instagram: @ana.propria",
        ),
        (
            "cities",
            json!(["Cidade atendida"]),
            "Cidades atendidas",
            "Cidade atendida",
        ),
        (
            "neighborhoods",
            json!(["Bairro atendido"]),
            "Bairros atendidos",
            "Bairro atendido",
        ),
        (
            "specialties",
            json!(["Especialidade própria"]),
            "Especialidades",
            "Especialidade própria",
        ),
        (
            "presentation",
            json!("Apresentação própria"),
            "Apresentação",
            "Apresentação própria",
        ),
        (
            "languages",
            json!(["Idioma próprio"]),
            "Idiomas",
            "Idioma próprio",
        ),
        (
            "experience",
            json!("Experiência própria"),
            "Experiência",
            "Experiência própria",
        ),
    ];
    let bank = [
        (
            "bank_name",
            json!("Banco próprio"),
            "Banco",
            "Banco próprio",
        ),
        ("bank_branch", json!("0001-2"), "Agência", "0001-2"),
        ("bank_account", json!("98765-4"), "Conta", "98765-4"),
        (
            "bank_account_type",
            json!("savings"),
            "Tipo de conta",
            "Conta poupança",
        ),
        (
            "pix_key_type",
            json!("email"),
            "Tipo da chave Pix",
            "E-mail",
        ),
        (
            "pix_key",
            json!("pix@example.com"),
            "Chave Pix",
            "pix@example.com",
        ),
    ];
    for (section, fields) in [("profile", expected.as_slice()), ("bank_details", &bank)] {
        let written = json[section].as_object().unwrap();
        assert_eq!(written.len(), fields.len(), "{section}");
        for (key, value, label, shown) in fields {
            assert_eq!(&written[*key], value, "{key}");
            let line = format!("<dt>{label}</dt><dd>{shown}</dd>");
            assert_eq!(page.matches(&line).count(), 1, "{line}");
        }
    }
}
