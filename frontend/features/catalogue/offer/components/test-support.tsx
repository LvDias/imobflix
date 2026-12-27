import { http, HttpResponse } from "msw";
import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect } from "vitest";
import { creciNumber } from "@/components/shared/listing-copy/broker-text";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { flat } from "@/features/properties/shared/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";

type Schemas = components["schemas"];
export type Row = Schemas["CatalogueDeskRowDto"];
export type Draft = Schemas["CatalogueDeskDto"];
export type Saved = Schemas["SaveCatalogueOfferBody"];

export const bruno: Schemas["CatalogueBrokerDto"] = {
  professional_name: "Bruno Inventado",
  creci: { number: "11111", state: "GO", is_company: false },
};
export const carla: Schemas["CatalogueBrokerDto"] = {
  professional_name: "Carla Fictícia",
  creci: { number: "22222", state: "GO", is_company: true },
};

export const row = (data: Partial<Row> = {}): Row => ({
  property_id: flat.id,
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Bueno",
  cover: [],
  price_cents: 65_000_000,
  offer_id: "0193e0a0-0000-7000-8000-0000000000c1",
  audience: "everyone",
  is_shown: true,
  is_reserved: false,
  is_on_site: false,
  reader_count: 0,
  holds: [],
  authorization_ends_on: "2099-12-31",
  restored_from: null,
  version: 3,
  ...data,
});

export const draft = (data: Partial<Draft> = {}): Draft => ({
  ...row(),
  source_hash: "lido",
  automatic_title: "Apartamento de 3 quartos, Setor Bueno",
  copy_title: null,
  copy_description: "Sol da manhã.",
  property_description: "Sol da manhã.",
  photos: [1, 2].map((place) => ({
    photo_id: `0193e0a0-0000-7000-8000-00000000000${place}`,
    is_chosen: true,
    caption: place === 1 ? "Sala" : null,
    images: [{ url: `https://arquivos.exemplo/${place}`, width: 320, height: 240 }],
  })),
  readers: [],
  absent_readers: 0,
  has_askers: false,
  has_changed_text: false,
  new_photos: 0,
  ...data,
});

export const neverOffered: Partial<Draft> = {
  offer_id: null,
  audience: null,
  is_shown: false,
  holds: ["partners_not_confirmed", "not_checked"],
  version: 0,
};

export const refuse = (status: number, message = "Erro", field: string | null = null, code = "not_found") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

/** The desk of one account. `sent` has what each write asked for, in order. */
export function serveDesk({ offered = [], others = [], opened = draft() }: { offered?: Row[]; others?: Row[]; opened?: Draft } = {}) {
  const state = { offered, opened };
  const sent: { what: string; body: unknown }[] = [];
  const page = (data: Row[]) => HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
  server.use(
    http.get("*/api/catalogue/desk", ({ request }) =>
      page(new URL(request.url).searchParams.get("is_offered") === "false" ? others : state.offered),
    ),
    http.get("*/api/catalogue/desk/:id", () => HttpResponse.json({ data: state.opened })),
    http.put("*/api/catalogue/desk/:id", async ({ request }) => {
      const body = (await request.json()) as Saved;
      sent.push({ what: "save", body });
      if (body.version !== state.opened.version || body.source_hash !== state.opened.source_hash) return refuse(409, "Mudou", null, "conflict");
      return HttpResponse.json({ data: row({ version: body.version + 1 }) });
    }),
    http.delete("*/api/catalogue/desk/:id", ({ params, request }) => {
      sent.push({ what: "take out", body: new URL(request.url).searchParams.get("version") });
      const out = state.offered.find(({ property_id }) => property_id === params.id) ?? row();
      state.offered = state.offered.filter((each) => each !== out);
      return HttpResponse.json({ data: { ...out, audience: null, offer_id: null, is_shown: false, version: out.version + 1 } });
    }),
    http.post("*/api/catalogue/desk/confirm", async ({ request }) => {
      sent.push({ what: "confirm all", body: await request.json() });
      state.offered = state.offered.map((each) =>
        each.audience === "everyone" ? { ...each, restored_from: null, holds: [], is_shown: true } : each,
      );
      return HttpResponse.json({ data: state.offered });
    }),
    http.post("*/api/catalogue/desk/:id/confirm", async ({ request }) => {
      sent.push({ what: "confirm readers", body: await request.json() });
      return HttpResponse.json({ data: row() });
    }),
    http.post("*/api/catalogue/brokers/search", async ({ request }) => {
      const { number } = (await request.json()) as Schemas["CatalogueCreciBody"];
      const found = [bruno, carla].find(({ creci }) => creciNumber(creci) === number);
      return found ? HttpResponse.json({ data: found }) : refuse(404);
    }),
    http.get("*/api/catalogue/offers/:id", () => refuse(404)),
    http.get("*/api/properties/:id", () => HttpResponse.json({ data: flat })),
    http.get("*/api/profile", () =>
      HttpResponse.json({
        data: {
          public: {
            professional_name: "Ana Exemplo",
            creci: { number: "00000", state: "GO", type: "individual", status: "active" },
            ...{ cities: ["Goiânia"], neighborhoods: [], specialties: [], languages: [] },
          },
          private: { has_creci_card: false, phones: [], social_links: [] },
          ...{ steps: [], missing_publishing_items: [] },
        },
      }),
    ),
  );
  return { sent, state };
}

type User = { permissions?: string[]; catalogue_enabled?: boolean; site_enabled?: boolean };

export function renderAs(
  ui: React.ReactNode,
  { permissions = ["workspace:write", "property:read"], catalogue_enabled = true, site_enabled = false }: User = {},
) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, {
    ...{ id: "pessoa-ana", name: "Ana Exemplo", email: "ana@exemplo.com", properties_enabled: true },
    ...(catalogue_enabled && { catalogue_enabled }),
    ...(site_enabled && { site_enabled }),
    workspace: { id: "conta", role: "owner", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "owner", kind: "individual" }],
  });
  return render(
    <QueryClientProvider client={client}>
      {ui}
      <Toaster />
    </QueryClientProvider>,
  );
}

type Place = ReturnType<typeof within>;

/** The main button of a step waits half a second, so that a double press does not skip one. */
export async function press(name: string | RegExp, place: Place = screen) {
  await waitFor(() => expect(place.getByRole("button", { name })).toBeEnabled());
  await userEvent.click(place.getByRole("button", { name }));
}

export const nextStep = async (place: Place, title: string) => {
  await press("Continuar", place);
  await waitFor(() => expect(place.getByRole("heading", { level: 3, name: title })).toHaveFocus());
};

export const checkLabel = "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel.";
export const partnersLabel = "A autorização assinada permite que outros corretores ofereçam este imóvel.";
