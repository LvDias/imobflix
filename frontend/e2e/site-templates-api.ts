import type { BrowserContext } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { answerOf, siteIn } from "./broker-site-api";
import { templates } from "./site-templates-looks";
import { owner } from "./test";

type Schemas = components["schemas"];
type MySite = Schemas["MySiteDto"];
type OwnTemplate = Schemas["SiteOwnTemplateDto"];

export const ownId = (place: number) => `0193e0a0-0000-7000-8000-0000000000${place + 10}`;

export const ownTemplate = (place: number, changes: Partial<OwnTemplate> = {}): OwnTemplate => ({
  id: ownId(place),
  version: 1,
  name: "Casas de campo",
  accent: "blue",
  look: { ...templates[1].look, from: { ready: null, template_id: ownId(place) } },
  ...changes,
});

const siteOf = (changes: Partial<MySite>): MySite => ({
  version: 4,
  state: "off",
  missing: [],
  address: "ana-exemplo",
  address_changes_left: 5,
  accent: "green",
  headline: "Encontro com você a casa certa em Goiânia, sem pressa e sem visita à toa.",
  whatsapp: "+5562999990000",
  look: templates[0].look,
  look_name: templates[0].name,
  own_template_state: null,
  is_look_unreadable: false,
  has_previous_look: false,
  look_notices: [],
  has_active_form: true,
  listings: { chosen: 15, shown: 15, shown_for_sale: 14, shown_for_rent: 2, with_hold: 0, waiting_check: 0 },
  is_indexed: false,
  off_reason: null,
  next_address_change_on: null,
  portrait: null,
  ...changes,
});

/** The own site and its templates, kept while the test goes: they answer as the API does. */
export async function openOwnSite(context: BrowserContext, changes: Partial<MySite> = {}, own: OwnTemplate[] = []) {
  let site = siteOf(changes);
  let previous = site;
  const sent: { path: string; body: unknown }[] = [];
  const save = (next: Partial<MySite>) => {
    const before = site;
    site = { ...site, ...next, version: site.version + 1, is_look_unreadable: false, has_previous_look: true };
    previous = before;
  };
  const conflict = { status: 409, json: { error: { code: "conflict", message: "Mudou" } } };

  await context.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, site_enabled: true } } }));
  await context.route("**/api/site", (route) => route.fulfill({ json: { data: site } }));
  await context.route("**/api/site/templates", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: { data: { ready: templates, own, unreadable: [] } } });
    const { name, accent, look } = route.request().postDataJSON() as Schemas["SaveSiteTemplateBody"];
    sent.push({ path: "/api/site/templates", body: { name, accent, look } });
    if (own.some((other) => other.name.toLowerCase() === name.toLowerCase())) {
      return route.fulfill({ status: 422, json: { error: { code: "validation", field: "name", message: "Você já tem um modelo com este nome." } } });
    }
    const id = ownId(own.length);
    const created = { id, version: 1, name, accent, look: { ...look, from: { ready: null, template_id: id } } };
    own = [...own, created];
    return route.fulfill({ status: 201, json: { data: created } });
  });
  await context.route("**/api/site/templates/*", (route) => {
    const url = new URL(route.request().url());
    const id = url.pathname.split("/").at(-1);
    const old = own.find((template) => template.id === id);
    if (!old) return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado." } } });
    const isInUse = site.look.from.template_id === id;
    if (route.request().method() === "DELETE") {
      sent.push({ path: url.pathname, body: url.search });
      own = own.filter((template) => template !== old);
      if (isInUse) site = { ...site, own_template_state: "deleted", look_name: "Modelo próprio, já apagado da lista" };
      return route.fulfill({ status: 204 });
    }
    const { version, name, accent, look } = route.request().postDataJSON() as Schemas["UpdateSiteTemplateBody"];
    sent.push({ path: url.pathname, body: { version, name, accent, look } });
    if (version !== old.version) return route.fulfill(conflict);
    const saved = { ...old, version: version + 1, name, accent, look: { ...look, from: old.look.from } };
    own = own.map((template) => (template === old ? saved : template));
    if (isInUse) site = { ...site, own_template_state: "changed", look_name: name };
    return route.fulfill({ json: { data: saved } });
  });
  await context.route("**/api/site/preview/photos/**", (route) =>
    route.fulfill({ contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3"/>' }),
  );
  await context.route("**/api/site/look", (route) => {
    const body = route.request().postDataJSON() as Schemas["ChangeSiteLookBody"];
    sent.push({ path: "/api/site/look", body });
    if (body.version !== site.version) return route.fulfill(conflict);
    const mine = own.find(({ id }) => id === body.template_id);
    const chosen = mine ?? templates.find(({ look }) => look.from.ready === body.ready)!;
    save({ look: chosen.look, look_name: chosen.name, own_template_state: mine ? "current" : null, ...(mine && { accent: mine.accent }) });
    return route.fulfill({ json: { data: site } });
  });
  await context.route("**/api/site/look/undo", (route) => {
    const body = route.request().postDataJSON() as Schemas["UndoSiteLookBody"];
    sent.push({ path: "/api/site/look/undo", body });
    if (body.version !== site.version) return route.fulfill(conflict);
    save({ look: previous.look, look_name: previous.look_name, own_template_state: previous.own_template_state });
    return route.fulfill({ json: { data: site } });
  });
  // The preview has the content of the public site of that template.
  await context.route(/\/api\/site\/preview(\/listings.*|\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    if (route.request().method() === "POST") {
      return route.fulfill({ json: siteIn(route.request().postDataJSON() as Schemas["PreviewSiteDraftBody"]) });
    }
    const asked = url.searchParams.get("template_id") ?? (url.searchParams.has("ready") ? null : site.look.from.template_id);
    const mine = own.find(({ id }) => id === asked);
    if (mine && url.pathname.endsWith("/preview")) return route.fulfill({ json: siteIn(mine) });
    const ready = url.searchParams.get("ready") ?? site.look.from.ready ?? "showcase";
    url.pathname = url.pathname.replace("/api/site/preview", `/api/public/sites/modelo-${ready}`);
    const { status, body } = answerOf(url);
    return route.fulfill({ status, json: body });
  });
  return { sent, change: (next: Partial<MySite>) => (site = { ...site, ...next, version: site.version + 1 }) };
}
