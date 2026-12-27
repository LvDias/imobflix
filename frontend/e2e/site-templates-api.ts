import type { BrowserContext } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { answerOf } from "./broker-site-api";
import { templates } from "./site-templates-looks";
import { owner } from "./test";

type Schemas = components["schemas"];
type MySite = Schemas["MySiteDto"];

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

/** The own site, kept while the test goes: choosing and undoing answer as the API does. */
export async function openOwnSite(context: BrowserContext, changes: Partial<MySite> = {}) {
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
  await context.route("**/api/site/templates", (route) => route.fulfill({ json: { data: { ready: templates } } }));
  await context.route("**/api/site/look", (route) => {
    const body = route.request().postDataJSON() as Schemas["ChangeSiteLookBody"];
    sent.push({ path: "/api/site/look", body });
    if (body.version !== site.version) return route.fulfill(conflict);
    const chosen = templates.find(({ look }) => look.from.ready === body.ready)!;
    save({ look: chosen.look, look_name: chosen.name });
    return route.fulfill({ json: { data: site } });
  });
  await context.route("**/api/site/look/undo", (route) => {
    const body = route.request().postDataJSON() as Schemas["UndoSiteLookBody"];
    sent.push({ path: "/api/site/look/undo", body });
    if (body.version !== site.version) return route.fulfill(conflict);
    save({ look: previous.look, look_name: previous.look_name });
    return route.fulfill({ json: { data: site } });
  });
  // The preview has the content of the public site of that template.
  await context.route(/\/api\/site\/preview(\/listings.*|\?.*)?$/, (route) => {
    const url = new URL(route.request().url());
    const ready = url.searchParams.get("ready") ?? site.look.from.ready;
    url.pathname = url.pathname.replace("/api/site/preview", `/api/public/sites/modelo-${ready}`);
    const { status, body } = answerOf(url);
    return route.fulfill({ status, json: body });
  });
  return { sent, change: (next: Partial<MySite>) => (site = { ...site, ...next, version: site.version + 1 }) };
}
