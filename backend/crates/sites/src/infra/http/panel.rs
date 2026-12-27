use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::listing::{PhotoPlace, SiteImageDto, SiteListingPageResponse, SiteListingResponse};
use super::look::{
    PreviewSiteDraftBody, SiteLookNoticeDto, SiteTemplateLookDto, SiteTemplatesDto,
    SiteTemplatesResponse,
};
use super::options::{
    SiteAccentDto, SiteMissingItemDto, SiteOwnTemplateStateDto, SiteReadyLookDto,
};
use super::public::{SiteContentDto, SiteCreciDto, SiteListingsQuery, portrait_images};
use super::{found, panel_door, portrait_files, strict, webp};
use crate::application::door::OwnSite;
use crate::application::my_site::{MySite, MySiteDesk, SiteState};
use crate::application::pages::SitePages;
use crate::application::portraits::ImageRoom;
use crate::application::ports::{FormSettings, ListingCounts, SaveFormSettings};
use crate::application::repositories::traits::{SiteRepository, TemplateRepository};
use crate::application::usecases::preview::{PreviewUseCase, PreviewedLook, SitePreview};
use crate::application::usecases::site::change_address::{
    ChangeAddressRequest, ChangeAddressUseCase,
};
use crate::application::usecases::site::change_look::{
    ChangeLookRequest, ChangeLookUseCase, ChosenTemplate,
};
use crate::application::usecases::site::check_address::{CheckAddressRequest, CheckAddressUseCase};
use crate::application::usecases::site::get::GetSiteUseCase;
use crate::application::usecases::site::get_form::GetFormUseCase;
use crate::application::usecases::site::list_templates::ListTemplatesUseCase;
use crate::application::usecases::site::set_portrait::{SetPortraitRequest, SetPortraitUseCase};
use crate::application::usecases::site::set_state::{SetStateRequest, SetStateUseCase};
use crate::application::usecases::site::undo_look::{UndoLookRequest, UndoLookUseCase};
use crate::application::usecases::site::update::{UpdateSiteRequest, UpdateSiteUseCase};
use crate::application::usecases::site::update_form::{UpdateFormRequest, UpdateFormUseCase};
use crate::context::SitesContext;
use crate::enterprise::entities::OffReason;

#[derive(OpenApi)]
#[openapi(paths(
    get_site,
    update_site,
    get_site_address_availability,
    change_site_address,
    set_site_state,
    set_site_portrait,
    list_site_templates,
    change_site_look,
    undo_site_look,
    get_site_form,
    update_site_form,
    preview_site,
    preview_site_draft,
    preview_site_listings,
    preview_site_listing,
    preview_site_photo,
    preview_site_portrait
))]
pub struct ApiDoc;

#[derive(Clone)]
struct PanelState {
    get: Arc<GetSiteUseCase>,
    update: Arc<UpdateSiteUseCase>,
    check_address: Arc<CheckAddressUseCase>,
    change_address: Arc<ChangeAddressUseCase>,
    set_state: Arc<SetStateUseCase>,
    set_portrait: Arc<SetPortraitUseCase>,
    list_templates: Arc<ListTemplatesUseCase>,
    change_look: Arc<ChangeLookUseCase>,
    undo_look: Arc<UndoLookUseCase>,
    get_form: Arc<GetFormUseCase>,
    update_form: Arc<UpdateFormUseCase>,
    preview: Arc<PreviewUseCase>,
}

impl PanelState {
    fn new(
        context: &SitesContext,
        sites: Arc<dyn SiteRepository>,
        templates: Arc<dyn TemplateRepository>,
        room: ImageRoom,
    ) -> Self {
        let ports = &context.of_panel;
        let door = panel_door(context, sites.clone());
        let files = portrait_files(context, room.clone());
        let desk = MySiteDesk::new(
            sites.clone(),
            templates.clone(),
            ports.forms.clone(),
            context.desk.clone(),
            SitePages::new(ports.listings.clone()),
            context.switches.is_indexed,
        );
        Self {
            get: Arc::new(GetSiteUseCase::new(
                door.clone(),
                desk.clone(),
                sites.clone(),
            )),
            update: Arc::new(UpdateSiteUseCase::new(door.clone(), desk.clone())),
            check_address: Arc::new(CheckAddressUseCase::new(door.clone(), sites.clone())),
            change_address: Arc::new(ChangeAddressUseCase::new(
                door.clone(),
                desk.clone(),
                sites.clone(),
            )),
            set_state: Arc::new(SetStateUseCase::new(
                door.clone(),
                desk.clone(),
                ports.forms.clone(),
            )),
            list_templates: Arc::new(ListTemplatesUseCase::new(door.clone(), templates.clone())),
            change_look: Arc::new(ChangeLookUseCase::new(
                door.clone(),
                desk.clone(),
                templates.clone(),
            )),
            undo_look: Arc::new(UndoLookUseCase::new(door.clone(), desk.clone())),
            set_portrait: Arc::new(SetPortraitUseCase::new(
                door.clone(),
                desk,
                ports.brokers.clone(),
                files.clone(),
            )),
            get_form: Arc::new(GetFormUseCase::new(door.clone(), ports.forms.clone())),
            update_form: Arc::new(UpdateFormUseCase::new(door.clone(), ports.forms.clone())),
            preview: Arc::new(PreviewUseCase {
                door,
                sites,
                templates,
                pages: SitePages::new(ports.listings.clone()),
                forms: ports.forms.clone(),
                listings: ports.listings.clone(),
                portraits: files,
                room,
            }),
        }
    }
}

pub fn router(
    context: &SitesContext,
    sites: Arc<dyn SiteRepository>,
    templates: Arc<dyn TemplateRepository>,
    room: ImageRoom,
) -> Router {
    Router::new()
        .route("/site", get(get_site).put(update_site))
        .route(
            "/site/address-availability",
            get(get_site_address_availability),
        )
        .route("/site/address", put(change_site_address))
        .route("/site/state", put(set_site_state))
        .route("/site/portrait", put(set_site_portrait))
        .route("/site/templates", get(list_site_templates))
        .route("/site/look", put(change_site_look))
        .route("/site/look/undo", post(undo_site_look))
        .route("/site/form", get(get_site_form).put(update_site_form))
        .route("/site/preview", get(preview_site).post(preview_site_draft))
        .route("/site/preview/listings", get(preview_site_listings))
        .route("/site/preview/listings/{code}", get(preview_site_listing))
        .route(
            "/site/preview/photos/{public_key}/{width}",
            get(preview_site_photo),
        )
        .route("/site/preview/portrait/{width}", get(preview_site_portrait))
        .with_state(PanelState::new(context, sites, templates, room))
}

/// `closed`: the broker turned it on, and something of the profile holds it now. `missing` says what.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SiteStateDto {
    Off,
    On,
    Closed,
}

impl From<SiteState> for SiteStateDto {
    fn from(state: SiteState) -> Self {
        match state {
            SiteState::Off => Self::Off,
            SiteState::On => Self::On,
            SiteState::Closed => Self::Closed,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(
    description = "broker: turned off in the panel. restore: a restore of the backup turned it off, for the broker to check it"
)]
pub enum SiteOffReasonDto {
    Broker,
    Restore,
}

impl From<OffReason> for SiteOffReasonDto {
    fn from(reason: OffReason) -> Self {
        match reason {
            OffReason::Broker => Self::Broker,
            OffReason::Restore => Self::Restore,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySitePortraitDto {
    /// WebP, without metadata.
    images: Vec<SiteImageDto>,
    /// The profile has another photo now, and the site still shows this one.
    is_outdated: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "chosen: the ones the broker put there. shown: the ones among them that the public may see now. One for sale and for rent counts in both"
)]
pub struct MySiteListingCountsDto {
    chosen: u32,
    shown: u32,
    shown_for_sale: u32,
    shown_for_rent: u32,
    /// Chosen and out in some purpose, or in all of them: as many as has_hold finds.
    with_hold: u32,
    /// Among with_hold, the ones out until their texts are checked again. They are the first of listMySiteListings.
    waiting_check: u32,
}

impl From<ListingCounts> for MySiteListingCountsDto {
    fn from(counts: ListingCounts) -> Self {
        Self {
            chosen: counts.chosen,
            shown: counts.shown,
            shown_for_sale: counts.shown_for_sale,
            shown_for_rent: counts.shown_for_rent,
            with_hold: counts.with_hold,
            waiting_check: counts.waiting_check,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySiteDto {
    /// The same for the look, the address, the state and the portrait. 0: nothing was saved yet.
    version: i64,
    state: SiteStateDto,
    /// What holds the profile. The site needs also an address and a way to be reached: WhatsApp or the form.
    missing: Vec<SiteMissingItemDto>,
    #[schema(example = "ana-exemplo")]
    address: Option<String>,
    /// From the professional name, and free now. Null when there is an address, or nothing to suggest.
    suggested_address: Option<String>,
    /// In the last 365 days, up to 5.
    address_changes_left: u32,
    /// Only with none left.
    #[schema(format = Date)]
    next_address_change_on: Option<String>,
    headline: Option<String>,
    accent: SiteAccentDto,
    look: SiteTemplateLookDto,
    #[schema(example = "Vitrine")]
    look_name: String,
    /// Null with a ready template.
    #[schema(required = true)]
    own_template_state: Option<SiteOwnTemplateStateDto>,
    /// The one that was saved cannot be read: look is the first template in its place, and choosing another one writes over it.
    is_look_unreadable: bool,
    /// Whether undoSiteLook has where to go back to.
    has_previous_look: bool,
    /// What of the look does not appear now. Empty: everything appears.
    look_notices: Vec<SiteLookNoticeDto>,
    #[schema(example = "5562999990000")]
    whatsapp: Option<String>,
    has_active_form: bool,
    /// Null: the site does not use the photo of the profile.
    portrait: Option<MySitePortraitDto>,
    listings: MySiteListingCountsDto,
    is_indexed: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    turned_on_at: Option<OffsetDateTime>,
    /// Null when it is on, and when it was never on.
    off_reason: Option<SiteOffReasonDto>,
}

impl From<MySite> for MySiteDto {
    fn from(mine: MySite) -> Self {
        let is_outdated = mine.has_outdated_portrait();
        let site = mine.site;
        let portrait = site.portrait.map(|portrait| MySitePortraitDto {
            images: portrait_images(&portrait, PhotoPlace::Preview),
            is_outdated,
        });
        Self {
            version: site.version,
            state: mine.state.into(),
            missing: mine.broker.missing.into_iter().map(Into::into).collect(),
            address: site.address.map(|address| address.to_string()),
            suggested_address: mine.suggested_address.map(|address| address.to_string()),
            address_changes_left: mine.address_changes_left,
            next_address_change_on: mine.next_address_change_on.map(|day| day.to_string()),
            headline: site.headline,
            accent: site.accent.into(),
            look: (&site.look).into(),
            look_name: mine.look_name,
            own_template_state: mine.copy_state.map(Into::into),
            is_look_unreadable: site.is_look_unreadable,
            has_previous_look: site.previous_look.is_some(),
            look_notices: mine.look_notices.into_iter().map(Into::into).collect(),
            whatsapp: site.whatsapp.map(|whatsapp| whatsapp.digits().to_string()),
            has_active_form: mine.has_active_form,
            portrait,
            listings: mine.counts.into(),
            is_indexed: mine.is_indexed,
            turned_on_at: site.turned_on_at,
            off_reason: site.off_reason.map(Into::into),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySiteResponse {
    data: MySiteDto,
}

fn mine(data: MySite) -> Json<MySiteResponse> {
    Json(MySiteResponse { data: data.into() })
}

/// The broker may see it before the profile is complete and before choosing an address, so what the public always has
/// may still be missing here.
#[derive(Serialize, ToSchema)]
pub struct SitePreviewDto {
    #[schema(example = "ana-exemplo")]
    address: Option<String>,
    name: Option<String>,
    creci: Option<SiteCreciDto>,
    #[serde(flatten)]
    content: SiteContentDto,
}

impl From<SitePreview> for SitePreviewDto {
    fn from(preview: SitePreview) -> Self {
        let OwnSite { site, broker } = preview.own;
        Self {
            address: site.address.as_ref().map(ToString::to_string),
            name: broker.professional_name.clone(),
            creci: broker.creci.clone().map(Into::into),
            content: SiteContentDto::new(
                &site,
                broker,
                preview.form,
                preview.home,
                PhotoPlace::Preview,
            ),
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SitePreviewQuery {
    /// Without it and without template_id: the template that the site has.
    #[param(inline)]
    ready: Option<SiteReadyLookDto>,
    /// An own one, with its colour.
    template_id: Option<Uuid>,
}

/// `None` with neither.
fn chosen_template(
    ready: Option<SiteReadyLookDto>,
    template_id: Option<Uuid>,
) -> Result<Option<ChosenTemplate>, UseCaseError> {
    match (ready, template_id) {
        (Some(ready), None) => Ok(Some(ChosenTemplate::Ready(ready.into()))),
        (None, Some(id)) => Ok(Some(ChosenTemplate::Own(id))),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(one_template()),
    }
}

fn one_template() -> UseCaseError {
    UseCaseError::validation("ready", "Escolha um modelo.")
}

#[derive(Serialize, ToSchema)]
pub struct SitePreviewResponse {
    data: SitePreviewDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "All of them: null clears")]
pub struct UpdateSiteBody {
    pub version: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 120)]
    pub headline: Option<String>,
    pub accent: SiteAccentDto,
    /// Any phone with its country code. It appears to anybody.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required)]
    pub whatsapp: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SiteAddressQuery {
    #[param(min_length = 3, max_length = 40)]
    pub address: String,
}

#[derive(Serialize, ToSchema)]
pub struct SiteAddressAvailabilityDto {
    is_available: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SiteAddressAvailabilityResponse {
    data: SiteAddressAvailabilityDto,
}

#[derive(Deserialize, ToSchema)]
pub struct ChangeSiteAddressBody {
    pub version: i64,
    #[schema(min_length = 3, max_length = 40)]
    pub address: String,
}

#[derive(Deserialize, ToSchema)]
pub struct SetSiteStateBody {
    pub version: i64,
    pub is_on: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct SetSitePortraitBody {
    pub version: i64,
    /// True again takes the photo that the profile has now.
    pub is_used: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(description = "One of ready and template_id")]
pub struct ChangeSiteLookBody {
    pub version: i64,
    pub ready: Option<SiteReadyLookDto>,
    /// An own one, which also has its colour.
    pub template_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoSiteLookBody {
    pub version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct SiteFormSettingsDto {
    version: i64,
    is_active: bool,
    consent_text: Option<String>,
    consent_version: Option<i32>,
    notice: Option<String>,
    policy_url: Option<String>,
}

impl From<FormSettings> for SiteFormSettingsDto {
    fn from(form: FormSettings) -> Self {
        Self {
            version: form.version,
            is_active: form.is_active,
            consent_text: form.consent_text,
            consent_version: form.consent_version,
            notice: form.notice,
            policy_url: form.policy_url,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteFormSettingsResponse {
    pub data: SiteFormSettingsDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "All of them: null clears")]
pub struct UpdateSiteFormBody {
    version: i64,
    is_active: bool,
    #[schema(max_length = 2000)]
    consent_text: String,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 500)]
    policy_url: Option<String>,
}

impl From<UpdateSiteFormBody> for SaveFormSettings {
    fn from(body: UpdateSiteFormBody) -> Self {
        Self {
            version: body.version,
            is_active: body.is_active,
            consent_text: body.consent_text,
            policy_url: body.policy_url,
        }
    }
}

#[utoipa::path(
    get,
    path = "/site",
    tag = "site",
    operation_id = "getSite",
    responses(
        (status = 200, description = "Also before the first save, with version 0 and what is suggested", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
    )
)]
async fn get_site(
    State(state): State<PanelState>,
    actor: Actor,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    Ok(mine(state.get.handle(&actor).await?.data))
}

#[utoipa::path(
    put,
    path = "/site",
    tag = "site",
    operation_id = "updateSite",
    request_body = UpdateSiteBody,
    responses(
        (status = 200, description = "Saved", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid field, or it would leave a site that is on without WhatsApp and without the form", body = ErrorBody),
    )
)]
async fn update_site(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<UpdateSiteBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = UpdateSiteRequest {
        version: body.version,
        headline: body.headline,
        accent: body.accent.into(),
        whatsapp: body.whatsapp,
    };
    Ok(mine(state.update.handle(&actor, request).await?.data))
}

#[utoipa::path(
    get,
    path = "/site/address-availability",
    tag = "site",
    operation_id = "getSiteAddressAvailability",
    params(SiteAddressQuery),
    responses(
        (status = 200, description = "The same answer for one that is taken, reserved or was of somebody", body = SiteAddressAvailabilityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 422, description = "Out of the rule of an address", body = ErrorBody),
    )
)]
async fn get_site_address_availability(
    State(state): State<PanelState>,
    actor: Actor,
    query: Result<Query<SiteAddressQuery>, QueryRejection>,
) -> Result<Json<SiteAddressAvailabilityResponse>, UseCaseError> {
    let address = query?.0.address;
    let request = CheckAddressRequest { address };
    let is_available = state
        .check_address
        .handle(&actor, request)
        .await?
        .is_available;
    let data = SiteAddressAvailabilityDto { is_available };
    Ok(Json(SiteAddressAvailabilityResponse { data }))
}

#[utoipa::path(
    put,
    path = "/site/address",
    tag = "site",
    operation_id = "changeSiteAddress",
    request_body = ChangeSiteAddressBody,
    responses(
        (status = 200, description = "Saved. The old one leads to it", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: the address was just taken, or it was changed 5 times in 365 days", body = ErrorBody),
        (status = 422, description = "Out of the rule of an address", body = ErrorBody),
    )
)]
async fn change_site_address(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<ChangeSiteAddressBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(ChangeSiteAddressBody { version, address }) = body?;
    let request = ChangeAddressRequest { version, address };
    Ok(mine(
        state.change_address.handle(&actor, request).await?.data,
    ))
}

#[utoipa::path(
    put,
    path = "/site/state",
    tag = "site",
    operation_id = "setSiteState",
    request_body = SetSiteStateBody,
    responses(
        (status = 200, description = "Saved", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: something is missing to turn it on", body = ErrorBody),
    )
)]
async fn set_site_state(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<SetSiteStateBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(SetSiteStateBody { version, is_on }) = body?;
    let request = SetStateRequest { version, is_on };
    Ok(mine(state.set_state.handle(&actor, request).await?.data))
}

#[utoipa::path(
    put,
    path = "/site/portrait",
    tag = "site",
    operation_id = "setSitePortrait",
    request_body = SetSitePortraitBody,
    responses(
        (status = 200, description = "Saved, with copies without metadata of the photo that the profile has now", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "The profile has no photo, or it cannot be read", body = ErrorBody),
    )
)]
async fn set_site_portrait(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<SetSitePortraitBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(SetSitePortraitBody { version, is_used }) = body?;
    let request = SetPortraitRequest { version, is_used };
    Ok(mine(state.set_portrait.handle(&actor, request).await?.data))
}

#[utoipa::path(
    get,
    path = "/site/templates",
    tag = "site",
    operation_id = "listSiteTemplates",
    responses(
        (status = 200, description = "OK", body = SiteTemplatesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
    )
)]
async fn list_site_templates(
    State(state): State<PanelState>,
    actor: Actor,
) -> Result<Json<SiteTemplatesResponse>, UseCaseError> {
    let found = state.list_templates.handle(&actor).await?;
    let data = SiteTemplatesDto {
        ready: found.ready.into_iter().map(Into::into).collect(),
        own: found.own.into_iter().map(Into::into).collect(),
        unreadable: found.unreadable.into_iter().map(Into::into).collect(),
    };
    Ok(Json(SiteTemplatesResponse { data }))
}

#[utoipa::path(
    put,
    path = "/site/look",
    tag = "site",
    operation_id = "changeSiteLook",
    request_body = ChangeSiteLookBody,
    responses(
        (status = 200, description = "Saved: the site has a copy of the template, and its texts and properties are the same. An own one also brings its colour. On the air it changes at the next request", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the template is not of it", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Not a template", body = ErrorBody),
    )
)]
async fn change_site_look(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<ChangeSiteLookBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = ChangeLookRequest {
        version: body.version,
        template: chosen_template(body.ready, body.template_id)?.ok_or_else(one_template)?,
    };
    Ok(mine(state.change_look.handle(&actor, request).await?.data))
}

#[utoipa::path(
    post,
    path = "/site/look/undo",
    tag = "site",
    operation_id = "undoSiteLook",
    request_body = UndoSiteLookBody,
    responses(
        (status = 200, description = "Saved: the look and the colour of before the last change of template. Again, it goes back to the other", body = MySiteResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: there is none before", body = ErrorBody),
        (status = 422, description = "Not a version, or a field that does not exist", body = ErrorBody),
    )
)]
async fn undo_site_look(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<UndoSiteLookBody>, JsonRejection>,
) -> Result<Json<MySiteResponse>, UseCaseError> {
    let Json(UndoSiteLookBody { version }) = body?;
    let request = UndoLookRequest { version };
    Ok(mine(state.undo_look.handle(&actor, request).await?.data))
}

#[utoipa::path(
    get,
    path = "/site/form",
    tag = "site",
    operation_id = "getSiteForm",
    responses(
        (status = 200, description = "Also before the first save, with version 0 and without a text", body = SiteFormSettingsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
    )
)]
async fn get_site_form(
    State(state): State<PanelState>,
    actor: Actor,
) -> Result<Json<SiteFormSettingsResponse>, UseCaseError> {
    let data = state.get_form.handle(&actor).await?.data.into();
    Ok(Json(SiteFormSettingsResponse { data }))
}

#[utoipa::path(
    put,
    path = "/site/form",
    tag = "site",
    operation_id = "updateSiteForm",
    request_body = UpdateSiteFormBody,
    responses(
        (status = 200, description = "Saved. A change of the text makes a new consent_version", body = SiteFormSettingsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid field, or it would leave a site that is on without WhatsApp and without the form", body = ErrorBody),
    )
)]
async fn update_site_form(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<UpdateSiteFormBody>, JsonRejection>,
) -> Result<Json<SiteFormSettingsResponse>, UseCaseError> {
    let settings = body?.0.into();
    let request = UpdateFormRequest { settings };
    let data = state.update_form.handle(&actor, request).await?.data.into();
    Ok(Json(SiteFormSettingsResponse { data }))
}

#[utoipa::path(
    get,
    path = "/site/preview",
    tag = "site",
    operation_id = "previewSite",
    params(SitePreviewQuery),
    responses(
        (status = 200, description = "What the public would get with the site on, also while it is off or closed. address, name and creci are null while they are missing. With ready or template_id, in that template, and nothing is saved", body = SitePreviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the template is not of it", body = ErrorBody),
        (status = 422, description = "Not a template", body = ErrorBody),
    )
)]
async fn preview_site(
    State(state): State<PanelState>,
    actor: Actor,
    query: Result<Query<SitePreviewQuery>, QueryRejection>,
) -> Result<Json<SitePreviewResponse>, UseCaseError> {
    let Query(SitePreviewQuery { ready, template_id }) = query?;
    let chosen = chosen_template(ready, template_id)?;
    let look = chosen.map_or(PreviewedLook::OfTheSite, PreviewedLook::Template);
    let data = state.preview.home(&actor, look).await?.into();
    Ok(Json(SitePreviewResponse { data }))
}

#[utoipa::path(
    post,
    path = "/site/preview",
    tag = "site",
    operation_id = "previewSiteDraft",
    request_body = PreviewSiteDraftBody,
    responses(
        (status = 200, description = "As in previewSite, in an arrangement that is still being made. Nothing is saved", body = SitePreviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 422, description = "On look: a repeated block, or without contact", body = ErrorBody),
    )
)]
async fn preview_site_draft(
    State(state): State<PanelState>,
    actor: Actor,
    body: Result<Json<Value>, JsonRejection>,
) -> Result<Json<SitePreviewResponse>, UseCaseError> {
    let PreviewSiteDraftBody { accent, look } = strict(body)?;
    let look = PreviewedLook::Draft(look.try_into()?, accent.into());
    let data = state.preview.home(&actor, look).await?.into();
    Ok(Json(SitePreviewResponse { data }))
}

#[utoipa::path(
    get,
    path = "/site/preview/listings",
    tag = "site",
    operation_id = "previewSiteListings",
    params(SiteListingsQuery),
    responses(
        (status = 200, description = "As in listPublicSiteListings", body = SiteListingPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn preview_site_listings(
    State(state): State<PanelState>,
    actor: Actor,
    query: Result<Query<SiteListingsQuery>, QueryRejection>,
) -> Result<Json<SiteListingPageResponse>, UseCaseError> {
    let listed = state.preview.list(&actor, query?.0.into()).await?;
    let response = SiteListingPageResponse::new(listed, PhotoPlace::Preview);
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/site/preview/listings/{code}",
    tag = "site",
    operation_id = "previewSiteListing",
    params(("code" = String, Path, example = "IM-0042")),
    responses(
        (status = 200, description = "As in getPublicSiteListing", body = SiteListingResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the property would not be on it", body = ErrorBody),
    )
)]
async fn preview_site_listing(
    State(state): State<PanelState>,
    actor: Actor,
    code: Result<Path<String>, PathRejection>,
) -> Result<Json<SiteListingResponse>, UseCaseError> {
    let listing = state.preview.listing(&actor, &found(code)?).await?;
    Ok(Json(SiteListingResponse::new(listing, PhotoPlace::Preview)))
}

#[utoipa::path(
    get,
    path = "/site/preview/photos/{public_key}/{width}",
    tag = "site",
    operation_id = "previewSitePhoto",
    params(("public_key" = Uuid, Path), ("width" = u32, Path)),
    responses(
        (status = 200, description = "Without metadata", body = Vec<u8>, content_type = "image/webp"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Of another account, out of the site, or without this width", body = ErrorBody),
    )
)]
async fn preview_site_photo(
    State(state): State<PanelState>,
    actor: Actor,
    path: Result<Path<(Uuid, u32)>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let (public_key, width) = found(path)?;
    let photo = state.preview.photo(&actor, public_key, width).await;
    photo.map(webp)
}

#[utoipa::path(
    get,
    path = "/site/preview/portrait/{width}",
    tag = "site",
    operation_id = "previewSitePortrait",
    params(("width" = u32, Path)),
    responses(
        (status = 200, description = "Without metadata", body = Vec<u8>, content_type = "image/webp"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The site does not use the photo, or there is no such width", body = ErrorBody),
    )
)]
async fn preview_site_portrait(
    State(state): State<PanelState>,
    actor: Actor,
    width: Result<Path<u32>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let portrait = state.preview.portrait(&actor, found(width)?).await;
    portrait.map(webp)
}
