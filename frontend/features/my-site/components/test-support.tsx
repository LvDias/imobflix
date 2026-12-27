import { http, HttpResponse } from "msw";
import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const newSite: Schemas["MySiteDto"] = {
  version: 0,
  state: "off",
  off_reason: null,
  missing: [],
  address: null,
  suggested_address: "ana-exemplo",
  address_changes_left: 5,
  next_address_change_on: null,
  accent: "black",
  headline: null,
  whatsapp: null,
  portrait: null,
  has_active_form: false,
  listings: { chosen: 0, shown: 0, shown_for_sale: 0, shown_for_rent: 0, with_hold: 0, waiting_check: 0 },
  is_indexed: false,
  turned_on_at: null,
  look: { from: { ready: "showcase", template_id: null }, home: [], opening: { picture: null, size: "large" }, contact_page: { picture: null } },
  look_name: "Vitrine",
  own_template_state: null,
  look_notices: [],
  is_look_unreadable: false,
  has_previous_look: false,
};

export const readySite: Schemas["MySiteDto"] = {
  ...newSite,
  version: 4,
  address: "ana-exemplo",
  suggested_address: null,
  whatsapp: "5562999990000",
  has_active_form: true,
  listings: { chosen: 3, shown: 2, shown_for_sale: 2, shown_for_rent: 1, with_hold: 1, waiting_check: 0 },
};

export const newForm: Schemas["SiteFormSettingsDto"] = {
  version: 0,
  is_active: false,
  consent_text: null,
  consent_version: null,
  notice: null,
  policy_url: null,
};
export const readyForm: Schemas["SiteFormSettingsDto"] = {
  version: 2,
  is_active: true,
  consent_text: "Autorizo Ana Exemplo a falar comigo. Contato: ana@exemplo.com.",
  consent_version: 1,
  notice: "Com o envio, também ficam guardados o endereço desta página e, se for de um imóvel, qual é ele.",
  policy_url: null,
};

export const broker: Schemas["PublicProfileDto"] = {
  professional_name: "Ana Exemplo",
  presentation: "Trabalho com imóveis desde 2015.",
  photo_url: "https://arquivos.exemplo/foto",
  creci: { number: "00000", state: "GO", type: "individual", status: "active" },
  cities: ["Goiânia"],
  neighborhoods: [],
  specialties: [],
  languages: [],
};

export const listing = (data: Partial<Schemas["MySiteListingRowDto"]> = {}): Schemas["MySiteListingRowDto"] => ({
  property_id: "0193e0a0-0000-7000-8000-0000000000f1",
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Exemplo",
  cover: [],
  is_chosen: true,
  is_shown: true,
  is_reserved: false,
  highlight_position: null,
  holds: [],
  purposes: [{ purpose: "sale", price_cents: 65_000_000, authorization_ends_on: "2099-12-31", holds: [] }],
  has_changed_text: false,
  new_photos: 0,
  version: 3,
  ...data,
});

export const draft = (data: Partial<Schemas["MySiteListingDto"]> = {}): Schemas["MySiteListingDto"] => ({
  ...listing(),
  source_hash: "lido",
  automatic_title: "Apartamento de 3 quartos, Setor Exemplo",
  site_title: null,
  site_description: "Sol da manhã.",
  property_description: "Sol da manhã.",
  photos: [1, 2].map((place) => ({
    photo_id: `0193e0a0-0000-7000-8000-00000000000${place}`,
    is_chosen: true,
    caption: place === 1 ? "Sala" : null,
    images: [{ url: `https://arquivos.exemplo/${place}`, width: 320, height: 240 }],
  })),
  ...data,
});

/** The row that the API answers after "Tirar do site": the texts and the photos stay, the check does not. */
export const takenOff = <Row extends Schemas["MySiteListingRowDto"]>(row: Row): Row => ({
  ...row,
  is_chosen: false,
  is_shown: false,
  highlight_position: null,
  holds: [...row.holds.filter((hold) => hold !== "not_checked"), "not_checked"],
  version: row.version + 1,
});

export const refuse = (status: number, message = "Erro", field: string | null = null, code = "error") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

export const page = <Row,>(data: Row[], total = data.length) =>
  HttpResponse.json({ data, meta: { page: 1, per_page: 20, total } });

type Start = {
  site?: Partial<Schemas["MySiteDto"]>;
  form?: Schemas["SiteFormSettingsDto"];
  profile?: Partial<Schemas["PublicProfileDto"]>;
  check?: Schemas["CreciCheckDto"] | null;
  chosen?: Schemas["MySiteListingRowDto"][];
  others?: Schemas["MySiteListingRowDto"][];
};

/** An API with memory. `sent` has what each write asked for, in order. */
export function serveSite({ site: given = readySite, form: givenForm = readyForm, profile, check = null, chosen = [], others = [] }: Start = {}) {
  let site: Schemas["MySiteDto"] = { ...readySite, ...given };
  let form = givenForm;
  const sent: { what: string; body: unknown }[] = [];
  const save = (what: string, change: (body: never) => Partial<Schemas["MySiteDto"]>) =>
    http.put(`*/api/site${what}`, async ({ request }) => {
      const body = (await request.json()) as { version: number };
      sent.push({ what, body });
      if (body.version !== site.version) return refuse(409, "Mudou", null, "conflict");
      const next = { ...site, ...change(body as never) };
      if (next.address_changes_left < 0) return refuse(409, "Você já mudou o endereço 5 vezes nos últimos 12 meses.", null, "refused");
      // As the API: the version only moves when something changed.
      if (JSON.stringify(next) !== JSON.stringify(site)) site = { ...next, version: site.version + 1 };
      return HttpResponse.json({ data: site });
    });
  server.use(
    http.get("*/api/site", () => HttpResponse.json({ data: site })),
    save("", ({ accent, headline, whatsapp }: Schemas["UpdateSiteBody"]) => ({
      accent,
      headline,
      whatsapp: whatsapp?.replace("+", "") ?? null,
    })),
    save("/address", ({ address }: Schemas["ChangeSiteAddressBody"]) => ({
      address,
      suggested_address: null,
      // The first choice is not a change.
      address_changes_left: site.address_changes_left - (site.address && site.address !== address ? 1 : 0),
    })),
    save("/portrait", ({ is_used }: Schemas["SetSitePortraitBody"]) => ({
      portrait: is_used ? { images: [{ url: "/api/site/preview/portrait/160", width: 160, height: 160 }], is_outdated: false } : null,
    })),
    save("/state", ({ is_on }: Schemas["SetSiteStateBody"]) => ({ state: is_on ? "on" : "off", off_reason: is_on ? null : "broker" })),
    http.get("*/api/site/address-availability", ({ request }) =>
      HttpResponse.json({ data: { is_available: new URL(request.url).searchParams.get("address") !== "tomado" } }),
    ),
    http.get("*/api/site/form", () => HttpResponse.json({ data: form })),
    http.put("*/api/site/form", async ({ request }) => {
      const body = (await request.json()) as Schemas["UpdateSiteFormBody"];
      sent.push({ what: "/form", body });
      if (body.version !== form.version) return refuse(409, "Mudou", null, "conflict");
      const isSameText = body.consent_text === form.consent_text && (body.policy_url ?? null) === form.policy_url;
      form = {
        is_active: body.is_active,
        consent_text: body.consent_text,
        policy_url: body.policy_url ?? null,
        notice: readyForm.notice,
        version: form.version + 1,
        consent_version: (form.consent_version ?? 0) + (isSameText ? 0 : 1),
      };
      site = { ...site, has_active_form: body.is_active };
      return HttpResponse.json({ data: form });
    }),
    http.get("*/api/profile", () =>
      HttpResponse.json({
        data: {
          public: { ...broker, ...profile },
          private: { has_creci_card: false, phones: [], social_links: [] },
          steps: [],
          missing_publishing_items: [],
          creci_check: check,
        },
      }),
    ),
    http.get("*/api/site/listings", ({ request }) => {
      const asked = new URL(request.url).searchParams;
      if (asked.get("has_hold") === "true") {
        return page(chosen.filter(({ holds, purposes }) => holds.length > 0 || purposes.some((purpose) => purpose.holds.length > 0)));
      }
      if (asked.get("is_chosen") !== "false") return page(chosen);
      const isReady = ({ purposes }: Schemas["MySiteListingRowDto"]) => purposes.some(({ holds }) => holds.length === 0);
      return page(asked.get("only_ready") === "true" ? others.filter(isReady) : others);
    }),
  );
  return { sent, change: (next: Partial<Schemas["MySiteDto"]>) => (site = { ...site, ...next, version: site.version + 1 }) };
}

export function renderPanel(ui: React.ReactNode, { permissions = ["workspace:write", "customer:read", "property:read"], site_enabled = true } = {}) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, {
    id: "pessoa-ana",
    name: "Ana Exemplo",
    email: "ana@exemplo.com",
    phone: "+5511912345678",
    properties_enabled: true,
    ...(site_enabled && { site_enabled }),
    workspace: { id: "conta", role: "owner", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "owner", kind: "individual" }],
  });
  return {
    client,
    ...render(
      <QueryClientProvider client={client}>
        {ui}
        <Toaster />
      </QueryClientProvider>,
    ),
  };
}
