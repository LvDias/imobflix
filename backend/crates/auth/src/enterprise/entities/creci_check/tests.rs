use time::macros::{date, datetime};

use super::*;
use crate::enterprise::entities::{Creci, ProfileData, Registration};
use crate::enterprise::value_objects::DocumentType;

const NOW: OffsetDateTime = datetime!(2026-12-26 17:05 UTC);

fn cpf(number: &str) -> Option<Document> {
    Some(Document::restore(DocumentType::Cpf, number.into()))
}

fn complete() -> ProfileData {
    ProfileData {
        identification: Identification {
            full_name: Some("Ana Exemplo da Silva".into()),
            professional_name: Some("Ana Exemplo".into()),
            document: cpf("52998224725"),
        },
        creci: Creci {
            number: Some("00.000-F".into()),
            state: Some("GO".into()),
            creci_type: Some(CreciType::Individual),
            status: Some(CreciStatus::Active),
            ..Creci::default()
        },
        creci_card: Some(StoredFile {
            workspace_id: Uuid::from_u128(1),
            key: "card".into(),
        }),
        versions: [1; ProfileStep::ALL.len()],
        ..ProfileData::default()
    }
}

fn profile(data: ProfileData) -> Profile {
    let registration = Registration {
        name: "Ana Exemplo da Silva".into(),
        holder_document: cpf("52998224725"),
    };
    Profile::restore(registration, data)
}

fn changed_by(change: impl FnOnce(&mut ProfileData)) -> Profile {
    let mut data = complete();
    change(&mut data);
    profile(data)
}

fn ask(previous: Option<CreciCheck>, profile: &Profile) -> CreciCheck {
    CreciCheck::ask(previous, Uuid::from_u128(7), profile, NOW).unwrap()
}

fn state(check: &CreciCheck, profile: &Profile) -> CreciCheckState {
    let said = CheckedData::of(profile);
    check.state(said.as_ref(), profile.file(ProfileFile::CreciCard))
}

fn answer(check: &CreciCheck, profile: &Profile) -> CreciCheckAnswer {
    check.answer(CheckedData::of(profile).as_ref())
}

fn approve(check: CreciCheck, profile: &Profile) -> Result<CreciCheck, UseCaseError> {
    let evidence = opened(&check);
    approve_with(check, profile, &evidence)
}

fn opened(check: &CreciCheck) -> Evidence {
    Evidence {
        version: check.version,
        saw_same_number: false,
        same_number_now: false,
        card_opened_at: Some(NOW),
    }
}

fn approve_with(
    check: CreciCheck,
    profile: &Profile,
    evidence: &Evidence,
) -> Result<CreciCheck, UseCaseError> {
    let state = state(&check, profile);
    let source = CreciCheckSource::Search;
    check.approve(state, source, evidence, Uuid::from_u128(9), NOW)
}

fn approved() -> CreciCheck {
    let profile = profile(complete());
    approve(ask(None, &profile), &profile).unwrap()
}

fn refuse(check: CreciCheck, profile: &Profile, code: CreciCheckReason) -> CreciCheck {
    let state = state(&check, profile);
    let version = check.version;
    let refused = check.refuse(state, version, code, None, Uuid::from_u128(9), NOW);
    refused.unwrap()
}

fn suspend(check: CreciCheck) -> Option<CreciCheck> {
    let suspended = check.suspend(
        true,
        CreciCheckReason::Reported,
        None,
        Uuid::from_u128(9),
        NOW,
    );
    suspended.unwrap()
}

#[test]
fn each_of_the_six_data_ends_the_check_and_put_back_brings_it_back() {
    let check = approved();
    assert_eq!(
        state(&check, &profile(complete())),
        CreciCheckState::Checked
    );
    let on = date!(2026 - 12 - 26);
    let checked = CreciCheckAnswer::Checked { on };
    assert_eq!(answer(&check, &profile(complete())), checked);
    let changes: [fn(&mut ProfileData); 6] = [
        |data| data.identification.full_name = Some("Bia Exemplo".into()),
        |data| data.identification.professional_name = None,
        |data| data.identification.document = cpf("11144477735"),
        |data| data.creci.number = Some("00.001-F".into()),
        |data| data.creci.state = Some("SP".into()),
        |data| data.creci.creci_type = Some(CreciType::Intern),
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let changed = changed_by(change);
        let now = (state(&check, &changed), answer(&check, &changed));
        let out = (CreciCheckState::DataChanged, CreciCheckAnswer::Barred);
        assert_eq!(now, out, "{index}");
    }
    let others: [fn(&mut ProfileData); 3] = [
        |data| data.creci_card = None,
        |data| data.creci.status = Some(CreciStatus::Suspended),
        |data| data.creci.agency = Some("Imobiliária Inventada".into()),
    ];
    for change in others {
        assert_eq!(answer(&check, &changed_by(change)), checked);
    }
}

#[test]
fn while_it_waits_another_photo_or_another_name_takes_it_out_of_the_queue() {
    let check = ask(None, &profile(complete()));
    assert_eq!(
        state(&check, &profile(complete())),
        CreciCheckState::Waiting
    );
    let changes: [fn(&mut ProfileData); 3] = [
        |data| data.creci_card = None,
        |data| data.creci_card.as_mut().unwrap().key = "another".into(),
        |data| data.identification.full_name = Some("Bia Exemplo".into()),
    ];
    for change in changes {
        let changed = changed_by(change);
        assert_eq!(state(&check, &changed), CreciCheckState::RequestChanged);
        let error = approve(check.clone(), &changed).err().unwrap();
        assert_eq!(error.status().as_u16(), 409);
    }
    assert_eq!(
        answer(&check, &profile(complete())),
        CreciCheckAnswer::NotChecked
    );
}

#[test]
fn only_an_approval_brings_back_who_is_barred() {
    let same = profile(complete());
    let another = changed_by(|data| data.creci.number = Some("1".into()));
    let is_barred =
        |check: &CreciCheck, profile: &Profile| answer(check, profile) == CreciCheckAnswer::Barred;

    let suspended = suspend(approved()).unwrap();
    let refused = refuse(ask(None, &same), &same, CreciCheckReason::NotFound);
    let lost = ask(Some(approved()), &another);
    for (check, profile) in [(suspended, &same), (refused, &same), (lost, &another)] {
        assert!(is_barred(&check, profile));
        let waiting = match check.waiting {
            Some(_) => check,
            None => ask(Some(check), profile),
        };
        assert!(is_barred(&waiting, profile));
        // Put back what it was, or refused only for the photo.
        assert!(is_barred(&waiting, &same));
        let bad_photo = refuse(waiting, profile, CreciCheckReason::CardUnreadable);
        assert!(is_barred(&bad_photo, profile));
        let approved = approve(ask(Some(bad_photo), profile), profile);
        assert!(!is_barred(&approved.unwrap(), profile));
    }

    let bad_photo = refuse(ask(None, &same), &same, CreciCheckReason::CardUnreadable);
    assert_eq!(answer(&bad_photo, &same), CreciCheckAnswer::NotChecked);
}

#[test]
fn a_suspension_counts_whatever_changed_and_only_once() {
    let another = changed_by(|data| data.creci.number = Some("1".into()));
    let waiting = ask(Some(approved()), &another);
    let suspended = suspend(waiting).unwrap();
    assert_eq!(state(&suspended, &another), CreciCheckState::Suspended);
    assert!(suspended.waiting.is_none());
    assert_eq!(suspended.version, 4);
    assert!(suspend(suspended).is_none());

    let reason = CreciCheckReason::NotActive;
    let never = ask(None, &another).suspend(false, reason, None, Uuid::from_u128(9), NOW);
    assert_eq!(never.err().unwrap().status().as_u16(), 409);
}

#[test]
fn nobody_approves_without_having_seen_the_card_and_what_there_is_now() {
    let same = profile(complete());
    let waiting = ask(None, &same);
    let before = NOW - Duration::seconds(1);
    type Change = fn(&mut Evidence);
    let cases: [(&str, Change); 4] = [
        ("refused", |seen| seen.card_opened_at = None),
        ("conflict", |seen| seen.version = 0),
        ("conflict", |seen| seen.same_number_now = true),
        ("conflict", |seen| seen.saw_same_number = true),
    ];
    for (code, change) in cases {
        let mut evidence = opened(&waiting);
        change(&mut evidence);
        let refused = approve_with(waiting.clone(), &same, &evidence);
        assert_eq!(refused.err().unwrap().body().error.code, code);
    }
    // The card of a request before this one.
    let mut evidence = opened(&waiting);
    evidence.card_opened_at = Some(before);
    assert!(approve_with(waiting.clone(), &same, &evidence).is_err());
    evidence = Evidence {
        saw_same_number: true,
        same_number_now: true,
        ..opened(&waiting)
    };
    assert!(approve_with(waiting.clone(), &same, &evidence).is_ok());

    // Checking again does not open the card.
    let mut evidence = opened(&approved());
    evidence.card_opened_at = None;
    assert!(approve_with(approved(), &same, &evidence).is_ok());

    let state = CreciCheckState::Waiting;
    let code = CreciCheckReason::NotFound;
    let old = waiting.refuse(state, 0, code, None, Uuid::from_u128(9), NOW);
    assert_eq!(old.err().unwrap().body().error.code, "conflict");
}

#[test]
fn nobody_decides_on_their_own_creci() {
    let own = Uuid::from_u128(7);
    let check = ask(None, &profile(complete()));
    let waiting = CreciCheckState::Waiting;
    let source = CreciCheckSource::Contact;
    let approved = check
        .clone()
        .approve(waiting, source, &opened(&check), own, NOW);
    assert!(approved.is_err());
    let code = CreciCheckReason::NotFound;
    let refused = check.clone().refuse(waiting, 1, code, None, own, NOW);
    assert!(refused.is_err());
    assert!(check.suspend(true, code, None, own, NOW).is_err());
}

#[test]
fn what_is_missing_comes_in_the_order_of_the_screen() {
    assert!(missing_to_ask(&profile(complete())).is_empty());
    // The name and the CPF of the sign-up fill the step, and nobody said them here.
    assert_eq!(
        missing_to_ask(&profile(ProfileData::default())),
        [
            "full_name",
            "professional_name",
            "document",
            "creci_number",
            "creci_state",
            "creci_type",
            "creci_status",
            "creci_card"
        ]
    );
    let intern = changed_by(|data| data.creci.creci_type = Some(CreciType::Intern));
    assert_eq!(missing_to_ask(&intern), ["creci_type"]);
    let cancelled = changed_by(|data| data.creci.status = Some(CreciStatus::Cancelled));
    assert_eq!(missing_to_ask(&cancelled), ["creci_status"]);

    let refused = CreciCheck::ask(None, Uuid::from_u128(7), &intern, NOW);
    let body = refused.err().unwrap().body();
    assert_eq!(body.error.field.as_deref(), Some("creci_type"));
}

#[test]
fn asking_twice_is_refused_and_asking_after_a_change_is_not() {
    let same = profile(complete());
    let waiting = ask(None, &same);
    for already in [waiting.clone(), approved()] {
        let refused = CreciCheck::ask(Some(already), Uuid::from_u128(7), &same, NOW);
        assert_eq!(refused.err().unwrap().body().error.code, "refused");
    }
    let another = changed_by(|data| data.creci_card.as_mut().unwrap().key = "another".into());
    let again = ask(Some(waiting), &another);
    assert_eq!((again.version, again.barred_at), (2, None));
}

#[test]
fn the_day_to_check_again_is_the_one_of_brazil() {
    // Still 26/12 in São Paulo.
    let late = datetime!(2026-12-27 01:00 UTC);
    assert_eq!(check_again_on(late), date!(2027 - 06 - 24));
}

#[test]
fn letters_of_a_number_count_and_its_punctuation_and_first_zeros_do_not() {
    assert_eq!(comparable_number(" 12.345-f "), comparable_number("12345F"));
    assert_eq!(comparable_number("0.012345-F"), comparable_number("12345F"));
    assert_ne!(comparable_number("12345-S"), comparable_number("12345"));
    assert_ne!(comparable_number("123450"), comparable_number("12345"));
}

#[test]
fn a_reason_serves_for_its_decision_and_only_other_has_a_text() {
    use CreciCheckDecision::{Refused, Suspended};
    use CreciCheckReason::{CardUnreadable, NotFound, Other, Reported};
    let text = |chars: usize| Some("á".repeat(chars));
    for (decision, code, message, field) in [
        (Refused, CardUnreadable, None, None),
        (Suspended, Reported, None, None),
        (Refused, NotFound, Some("  ".into()), None),
        (Refused, Other, text(10), None),
        (Suspended, Other, text(300), None),
        (Refused, Reported, None, Some("reason")),
        (Suspended, CardUnreadable, None, Some("reason")),
        (Refused, NotFound, text(20), Some("message")),
        (Refused, Other, None, Some("message")),
        (Refused, Other, text(9), Some("message")),
        (Refused, Other, text(301), Some("message")),
    ] {
        let said = Reason::new(decision, code, message);
        let refused = said.err().and_then(|error| error.body().error.field);
        assert_eq!(refused.as_deref(), field, "{decision:?} {code:?}");
    }
}

#[test]
fn the_version_of_the_consent_is_of_the_text_on_the_screen() {
    let text = "Uma pessoa da nossa equipe vai abrir a foto da sua carteira e comparar nome, número, estado, tipo e \
                situação com a consulta do conselho. Ela também vê a foto do seu perfil e parte do seu CPF ou CNPJ. \
                Cada abertura da foto da carteira fica registrada, e você vê a data aqui.";
    // With another text on the screen, both change here.
    assert_eq!(CONSENT_VERSION, 1);
    let screen = include_str!(
        "../../../../../../../frontend/features/profile/components/creci-check-card.tsx"
    );
    assert!(screen.contains(&format!("description=\"{text}\"")));
    assert!(screen.contains(&format!("consentVersion = {CONSENT_VERSION};")));
    let guide = include_str!("../../../../../../../docs/product/screens/creci-check.md");
    assert!(guide.contains(text));
}
