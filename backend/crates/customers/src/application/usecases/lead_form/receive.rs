use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError, clock};
use uuid::Uuid;

use super::open::OpenForm;
use crate::application::ports::{
    Limits, MemberDirectory, PropertyDirectory, RegisteredProperty, SiteFormLimits,
};
use crate::application::repositories::traits::{SiteLead, SiteLeadRepository, SiteSubmission};
use crate::enterprise::entities::{Contact, ContactData, Lead, LeadData, Utm};
use crate::enterprise::value_objects::text::{SHORT, TITLE};
use crate::enterprise::value_objects::{Email, LeadSource, LegalBasis, WhatsApp};

/// How many times the property is read again when it changes while the lead is being stored.
const LINK_ATTEMPTS: usize = 3;

/// The property of the page of the site that we host. Found by the server, never written by the visitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteInterest {
    pub code_number: i32,
    /// `None`: it is not on the site any more.
    pub property: Option<ShownProperty>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownProperty {
    pub id: Uuid,
    /// The one that the visitor read.
    pub title: String,
    pub is_to_rent: bool,
}

impl SiteInterest {
    fn text(&self) -> String {
        let code = format!("IM-{:04}", self.code_number);
        let Some(property) = &self.property else {
            return format!("{code} (o anúncio já tinha mudado)");
        };
        let purpose = match property.is_to_rent {
            true => " (para alugar)",
            false => " (para comprar)",
        };
        let named: String = format!("{code} · {}", property.title)
            .chars()
            .take(TITLE - purpose.chars().count())
            .collect();
        format!("{named}{purpose}")
    }

    /// The deals of today are only of sale. Who wants to rent enters without the link, which would bring the price
    /// of the sale.
    fn to_link(&self) -> Option<Uuid> {
        let property = self.property.as_ref()?;
        (!property.is_to_rent).then_some(property.id)
    }
}

#[derive(Clone, Default)]
pub struct SiteLeadFields {
    pub submission_id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub email: Option<String>,
    pub message: Option<String>,
    pub property_of_interest: Option<String>,
    /// Takes the place of `property_of_interest`.
    pub interest: Option<SiteInterest>,
    pub down_payment_cents: Option<i64>,
    pub desired_installment_cents: Option<i64>,
    pub campaign: Option<String>,
    pub utm: Utm,
    pub page_url: String,
    pub consent: bool,
    pub consent_version: Option<i32>,
    pub trap: Option<String>,
}

pub struct ReceiveSiteLeadRequest {
    pub open: OpenForm,
    pub client: String,
    pub fields: SiteLeadFields,
}

pub struct ReceiveSiteLeadUseCase {
    site_lead_repository: Arc<dyn SiteLeadRepository>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
    limits: Arc<dyn Limits>,
    site_form_limits: SiteFormLimits,
}

impl ReceiveSiteLeadUseCase {
    pub fn new(
        site_lead_repository: Arc<dyn SiteLeadRepository>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
        limits: Arc<dyn Limits>,
        site_form_limits: SiteFormLimits,
    ) -> Self {
        Self {
            site_lead_repository,
            members,
            properties,
            limits,
            site_form_limits,
        }
    }

    pub async fn handle(&self, request: ReceiveSiteLeadRequest) -> Result<(), UseCaseError> {
        let ReceiveSiteLeadRequest {
            open:
                OpenForm {
                    form,
                    site,
                    is_broker_site,
                },
            client,
            fields,
        } = request;
        if filled(fields.trap).is_some() {
            return Ok(());
        }
        if !fields.consent {
            return Err(UseCaseError::validation(
                "consent",
                "Marque a autorização para enviar.",
            ));
        }
        let page_url = site.page(&fields.page_url)?;
        let consent_version = fields
            .consent_version
            .filter(|version| form.had_consent(*version));
        let workspace_id = form.workspace_id();
        let now = clock::now();
        let whatsapp = WhatsApp::parse(&fields.whatsapp)?;
        let contact = Contact::new(
            workspace_id,
            ContactData {
                email: filled(fields.email)
                    .map(|email| Email::parse(&email))
                    .transpose()?,
                source: Some(LeadSource::Site),
                legal_basis: match consent_version {
                    Some(_) => LegalBasis::Consent,
                    None => LegalBasis::PreContract,
                },
                ..ContactData::named(fields.name, whatsapp.clone(), now)
            },
            now,
        )?;
        let lead = Lead::new(
            workspace_id,
            LeadData {
                contact_id: contact.id(),
                deal_id: Uuid::nil(),
                intent: form.data().intent,
                source: Some(LeadSource::Site),
                campaign: clipped(fields.campaign),
                utm: Utm {
                    source: clipped(fields.utm.source),
                    medium: clipped(fields.utm.medium),
                    campaign: clipped(fields.utm.campaign),
                    term: clipped(fields.utm.term),
                    content: clipped(fields.utm.content),
                },
                property_of_interest: match &fields.interest {
                    Some(interest) => Some(interest.text()),
                    None => fields.property_of_interest,
                },
                down_payment_cents: fields.down_payment_cents,
                desired_installment_cents: fields.desired_installment_cents,
                message: fields.message,
                received_at: now,
                external_reference: None,
            },
        )?;

        let submission_id = fields.submission_id;
        if self
            .site_lead_repository
            .is_stored(workspace_id, form.id(), submission_id)
            .await?
        {
            return Ok(());
        }
        if !self.admit(&client, form.id(), &whatsapp).await? {
            return Ok(());
        }
        let owner = self
            .members
            .list(workspace_id)
            .await?
            .into_iter()
            .find(|member| member.is_owner && member.is_active)
            .ok_or_else(|| UseCaseError::Internal("workspace without an owner".into()))?;
        let is_in_agency = owner.is_in_agency;
        let owner = Actor::new(owner.user_id, workspace_id, Vec::new(), Channel::System);
        let property_id = fields.interest.and_then(|interest| interest.to_link());
        let mut sent = SiteLead {
            owner,
            is_in_agency,
            contact,
            lead,
            property: None,
            submission: SiteSubmission {
                id: submission_id,
                form_id: form.id(),
                form_name: form.data().name.clone(),
                is_broker_site,
                consent_version,
                page_url,
            },
        };
        for _ in 0..LINK_ATTEMPTS {
            sent.property = self.property_to_link(&sent.owner, property_id).await?;
            match self.site_lead_repository.receive(&sent).await {
                Err(UseCaseError::Conflict(_)) if sent.property.is_some() => {}
                received => return received,
            }
        }
        sent.property = None;
        self.site_lead_repository.receive(&sent).await
    }

    /// Never refuses: without the property the person enters all the same.
    async fn property_to_link(
        &self,
        owner: &Actor,
        id: Option<Uuid>,
    ) -> Result<Option<RegisteredProperty>, UseCaseError> {
        let Some(id) = id else {
            return Ok(None);
        };
        let found = self.properties.find(owner, id).await?;
        Ok(found.filter(|property| {
            let is_gone = property.is_removed || property.is_anonymized || property.is_leaving;
            property.is_for_sale && !is_gone
        }))
    }

    async fn admit(
        &self,
        client: &str,
        form_id: Uuid,
        whatsapp: &WhatsApp,
    ) -> Result<bool, UseCaseError> {
        let SiteFormLimits {
            per_ip,
            per_form,
            per_whatsapp,
        } = self.site_form_limits;
        let form = form_id.to_string();
        self.limits
            .reserve(&[(per_ip, client), (per_form, &form)])
            .await?;
        let person = format!("{form}:{}", whatsapp.as_e164());
        match self.limits.reserve(&[(per_whatsapp, &person)]).await {
            Ok(()) => Ok(true),
            Err(UseCaseError::RateLimited { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

fn filled(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn clipped(value: Option<String>) -> Option<String> {
    value.map(|value| {
        value
            .chars()
            .filter(|c| !c.is_control())
            .take(SHORT)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::Member;
    use crate::application::ports::fakes::{
        InMemoryLimits, InMemoryMemberDirectory, InMemoryPropertyDirectory,
    };
    use crate::application::repositories::fakes::InMemorySiteLeadRepository;
    use crate::application::repositories::traits::{Arrival, LinkCopied, PropertyCopied};
    use crate::enterprise::entities::{LeadForm, LeadFormData, Property};
    use crate::enterprise::value_objects::{LeadIntent, PartyRole, SiteAddress};
    use crate::test_support::{lead_form_data, member, registered_property};

    struct Setup {
        form: LeadForm,
        owner: Member,
        repository: Arc<InMemorySiteLeadRepository>,
        use_case: ReceiveSiteLeadUseCase,
    }

    fn setup(intent: LeadIntent, repository: InMemorySiteLeadRepository) -> Setup {
        let properties = InMemoryPropertyDirectory::default();
        setup_with(Uuid::now_v7(), intent, repository, properties)
    }

    fn setup_with(
        workspace_id: Uuid,
        intent: LeadIntent,
        repository: InMemorySiteLeadRepository,
        properties: InMemoryPropertyDirectory,
    ) -> Setup {
        let data = LeadFormData {
            intent,
            ..lead_form_data()
        };
        let owner = Member {
            is_owner: true,
            ..member("Ana Inventada", true)
        };
        let members = InMemoryMemberDirectory::default()
            .with(workspace_id, member("Bia Inventada", true))
            .with(workspace_id, owner.clone());
        let repository = Arc::new(repository);
        Setup {
            form: LeadForm::new(workspace_id, data).unwrap(),
            owner,
            use_case: ReceiveSiteLeadUseCase::new(
                repository.clone(),
                Arc::new(members),
                Arc::new(properties),
                Arc::new(InMemoryLimits::default()),
                SiteFormLimits::default(),
            ),
            repository,
        }
    }

    impl Setup {
        async fn send(&self, client: &str, fields: SiteLeadFields) -> Result<(), UseCaseError> {
            let open = OpenForm {
                form: self.form.clone(),
                site: SiteAddress::parse("https://www.exemplo.com.br").unwrap(),
                is_broker_site: false,
            };
            let request = ReceiveSiteLeadRequest {
                open,
                client: client.into(),
                fields,
            };
            self.use_case.handle(request).await
        }
    }

    fn fields() -> SiteLeadFields {
        SiteLeadFields {
            submission_id: Uuid::now_v7(),
            name: "Caio Inventado".into(),
            whatsapp: "62900000001".into(),
            page_url: "https://www.exemplo.com.br/casa".into(),
            consent: true,
            consent_version: Some(1),
            ..SiteLeadFields::default()
        }
    }

    fn whatsapp(index: usize) -> SiteLeadFields {
        SiteLeadFields {
            whatsapp: format!("629{index:08}"),
            ..fields()
        }
    }

    #[tokio::test]
    async fn a_new_person_becomes_a_card_of_the_owner_with_consent_as_legal_basis() {
        for (intent, role) in [
            (LeadIntent::Buy, PartyRole::Buyer),
            (LeadIntent::Sell, PartyRole::Seller),
        ] {
            let setup = setup(intent, InMemorySiteLeadRepository::default());
            let sent = SiteLeadFields {
                email: Some(" ".into()),
                campaign: Some(format!("a\nb{}", "c".repeat(200))),
                ..fields()
            };
            setup.send("192.0.2.1", sent).await.unwrap();

            let arrivals = setup.repository.take_arrivals();
            let [
                Arrival::NewCard {
                    card,
                    possible_duplicate: false,
                },
            ] = arrivals.as_slice()
            else {
                panic!("expected one new card");
            };
            let contact = card.contact.as_ref().unwrap();
            assert_eq!(contact.data().source, Some(LeadSource::Site));
            assert_eq!(contact.data().legal_basis, LegalBasis::Consent);
            assert!(contact.data().email.is_none());
            assert_eq!(card.deal.data().assignees, [setup.owner.user_id]);
            assert_eq!(card.deal.data().parties[0].role, role);
            assert_eq!(card.deal.data().parties[0].contact_id, contact.id());
            let lead = card.lead.data();
            assert_eq!(
                (lead.contact_id, lead.deal_id),
                (contact.id(), card.deal.id())
            );
            assert_eq!((lead.intent, lead.source), (intent, Some(LeadSource::Site)));
            assert_eq!(lead.campaign.as_ref().unwrap().chars().count(), SHORT);
        }
    }

    #[tokio::test]
    async fn without_a_known_text_the_legal_basis_is_not_consent() {
        for (consent_version, legal_basis) in [
            (Some(1), LegalBasis::Consent),
            (Some(2), LegalBasis::PreContract),
            (Some(0), LegalBasis::PreContract),
            (None, LegalBasis::PreContract),
        ] {
            let setup = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
            let sent = SiteLeadFields {
                consent_version,
                ..fields()
            };
            setup.send("192.0.2.1", sent.clone()).await.unwrap();
            let Arrival::NewCard { card, .. } = setup.repository.take_arrivals().remove(0) else {
                panic!("expected a new card");
            };
            let contact = card.contact.unwrap();
            assert_eq!(contact.data().legal_basis, legal_basis);

            let unticked = SiteLeadFields {
                submission_id: Uuid::now_v7(),
                consent: false,
                ..sent
            };
            let refused = setup.send("192.0.2.1", unticked).await.unwrap_err();
            assert_eq!(refused.body().error.field.as_deref(), Some("consent"));
        }
    }

    #[tokio::test]
    async fn one_known_whatsapp_is_reused_and_several_make_a_marked_new_contact() {
        let [ana, bia, deal] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let arrive = async |known: Vec<Uuid>, open_deal| {
            let repository = InMemorySiteLeadRepository::knowing(known, open_deal);
            let setup = setup(LeadIntent::Buy, repository);
            setup.send("192.0.2.1", fields()).await.unwrap();
            setup.repository.take_arrivals().remove(0)
        };

        let Arrival::Joined(lead) = arrive(vec![ana], Some(deal)).await else {
            panic!("expected to join the open deal");
        };
        assert_eq!((lead.data().contact_id, lead.data().deal_id), (ana, deal));

        let Arrival::NewCard {
            card,
            possible_duplicate,
        } = arrive(vec![ana], None).await
        else {
            panic!("expected a new card");
        };
        assert!(card.contact.is_none() && !possible_duplicate);
        assert_eq!(card.deal.data().parties[0].contact_id, ana);

        let Arrival::NewCard {
            card,
            possible_duplicate,
        } = arrive(vec![ana, bia], None).await
        else {
            panic!("expected a new card");
        };
        assert!(card.contact.is_some() && possible_duplicate);
    }

    fn interested_in(property: &RegisteredProperty, is_to_rent: bool) -> SiteLeadFields {
        SiteLeadFields {
            interest: Some(SiteInterest {
                code_number: 1,
                property: Some(ShownProperty {
                    id: property.id,
                    title: "Apartamento no Setor Bueno".into(),
                    is_to_rent,
                }),
            }),
            ..fields()
        }
    }

    async fn card_of(
        found: RegisteredProperty,
        sent: SiteLeadFields,
        repository: InMemorySiteLeadRepository,
    ) -> Arrival {
        let workspace_id = Uuid::now_v7();
        let properties = InMemoryPropertyDirectory::default().with(workspace_id, found);
        let setup = setup_with(workspace_id, LeadIntent::Buy, repository, properties);
        setup.send("192.0.2.1", sent).await.unwrap();
        let mut arrivals = setup.repository.take_arrivals();
        assert_eq!(arrivals.len(), 1);
        arrivals.remove(0)
    }

    #[tokio::test]
    async fn who_wants_to_buy_gets_a_card_with_a_copy_of_the_property() {
        let property = registered_property();
        let sent = interested_in(&property, false);
        let arrival = card_of(
            property.clone(),
            sent,
            InMemorySiteLeadRepository::default(),
        )
        .await;

        let interest = arrival.lead().data().property_of_interest.as_deref();
        assert_eq!(
            interest,
            Some("IM-0001 · Apartamento no Setor Bueno (para comprar)")
        );
        let Arrival::NewCard { card, .. } = &arrival else {
            panic!("expected a new card");
        };
        let deal = card.deal.data();
        assert_eq!(deal.property.id, Some(property.id));
        assert_eq!(deal.property.title, Some(property.title.clone()));
        assert_eq!(deal.property.property_use, property.property_use);
        assert_eq!(
            deal.property.property_type,
            Some(property.property_type.clone())
        );
        assert_eq!(deal.value_cents, property.sale_price_cents);
        let copied = LinkCopied::Property(PropertyCopied::from(&property));
        assert_eq!(card.linked, Some(copied));
        assert_eq!(deal.parties.len(), 1);
    }

    #[tokio::test]
    async fn who_wants_to_rent_or_a_property_that_left_gives_a_card_without_the_link() {
        let property = registered_property();
        let off_the_site = SiteLeadFields {
            interest: Some(SiteInterest {
                code_number: 42,
                property: None,
            }),
            ..fields()
        };
        let with = |change: fn(&mut RegisteredProperty)| {
            let mut changed = property.clone();
            change(&mut changed);
            changed
        };
        let (rent, buy) = (
            interested_in(&property, true),
            interested_in(&property, false),
        );
        for (found, sent, interest) in [
            (
                property.clone(),
                rent,
                "IM-0001 · Apartamento no Setor Bueno (para alugar)",
            ),
            (
                property.clone(),
                off_the_site,
                "IM-0042 (o anúncio já tinha mudado)",
            ),
            (
                with(|p| p.is_removed = true),
                buy.clone(),
                "IM-0001 · Apartamento no Setor Bueno (para comprar)",
            ),
            (
                with(|p| p.is_anonymized = true),
                buy.clone(),
                "IM-0001 · Apartamento no Setor Bueno (para comprar)",
            ),
            (
                with(|p| p.is_leaving = true),
                buy.clone(),
                "IM-0001 · Apartamento no Setor Bueno (para comprar)",
            ),
            (
                with(|p| p.is_for_sale = false),
                buy.clone(),
                "IM-0001 · Apartamento no Setor Bueno (para comprar)",
            ),
            (
                with(|p| p.id = Uuid::now_v7()),
                buy,
                "IM-0001 · Apartamento no Setor Bueno (para comprar)",
            ),
        ] {
            let arrival = card_of(found, sent, InMemorySiteLeadRepository::default()).await;
            let text = arrival.lead().data().property_of_interest.as_deref();
            assert_eq!(text, Some(interest));
            let Arrival::NewCard { card, .. } = &arrival else {
                panic!("expected a new card");
            };
            assert!(card.deal.data().property == Property::default());
            assert_eq!((card.deal.data().value_cents, card.linked), (None, None));
        }
    }

    #[tokio::test]
    async fn a_property_that_changes_meanwhile_is_read_again_and_never_loses_the_person() {
        for (conflicts, is_linked) in [(0, true), (2, true), (3, false)] {
            let property = registered_property();
            let repository = InMemorySiteLeadRepository::conflicting(conflicts);
            let sent = interested_in(&property, false);
            let Arrival::NewCard { card, .. } = card_of(property, sent, repository).await else {
                panic!("expected a new card");
            };
            assert_eq!(card.linked.is_some(), is_linked, "{conflicts}");
        }
    }

    #[test]
    fn the_longest_title_still_leaves_the_purpose() {
        let interest = SiteInterest {
            code_number: 1,
            property: Some(ShownProperty {
                id: Uuid::now_v7(),
                title: "ã".repeat(TITLE),
                is_to_rent: true,
            }),
        };
        let text = interest.text();
        assert_eq!(text.chars().count(), TITLE);
        assert!(text.ends_with("ã (para alugar)"));
    }

    #[tokio::test]
    async fn invalid_fields_are_422_and_neither_store_nor_count() {
        let setup = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
        type Change = fn(&mut SiteLeadFields);
        let changes: [(&str, Change); 7] = [
            ("consent", |fields| fields.consent = false),
            ("name", |fields| fields.name = " ".into()),
            ("whatsapp", |fields| fields.whatsapp = "123".into()),
            ("email", |fields| fields.email = Some("ana".into())),
            ("message", |fields| fields.message = Some("a".repeat(2_001))),
            ("down_payment_cents", |fields| {
                fields.down_payment_cents = Some(-1)
            }),
            ("page_url", |fields| {
                fields.page_url = "https://outro.example/".into()
            }),
        ];
        for (field, change) in changes {
            let mut sent = fields();
            change(&mut sent);
            let error = setup.send("192.0.2.1", sent).await.unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        assert!(setup.repository.take_arrivals().is_empty());
        for index in 0..5 {
            setup.send("192.0.2.1", whatsapp(index)).await.unwrap();
        }
    }

    #[tokio::test]
    async fn the_trap_and_a_repeated_submission_are_accepted_and_store_nothing() {
        let setup = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
        let trapped = SiteLeadFields {
            trap: Some("x".into()),
            ..SiteLeadFields::default()
        };
        for _ in 0..10 {
            setup.send("192.0.2.1", trapped.clone()).await.unwrap();
        }
        assert!(setup.repository.take_arrivals().is_empty());

        let first = fields();
        for _ in 0..10 {
            setup.send("192.0.2.1", first.clone()).await.unwrap();
        }
        assert_eq!(setup.repository.take_arrivals().len(), 1);
    }

    #[tokio::test]
    async fn each_limit_holds_and_only_the_one_of_the_whatsapp_is_silent() {
        let by_ip = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
        for index in 0..5 {
            by_ip.send("192.0.2.1", whatsapp(index)).await.unwrap();
        }
        let refused = by_ip.send("192.0.2.1", whatsapp(5)).await.unwrap_err();
        assert_eq!(refused.status().as_u16(), 429);
        by_ip.send("192.0.2.2", whatsapp(5)).await.unwrap();

        let by_person = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
        for index in 0..5 {
            let client = format!("192.0.2.{index}");
            by_person.send(&client, fields()).await.unwrap();
        }
        assert_eq!(by_person.repository.take_arrivals().len(), 3);

        let by_form = setup(LeadIntent::Buy, InMemorySiteLeadRepository::default());
        for index in 0..200 {
            by_form
                .send(&index.to_string(), whatsapp(index))
                .await
                .unwrap();
        }
        let refused = by_form.send("x", whatsapp(200)).await.unwrap_err();
        assert!(refused.retry_after_seconds().is_some());
    }
}
