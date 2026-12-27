import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const offerId = "0193e0a0-0000-7000-8000-0000000000d1";

export const captor: Schemas["CatalogueBrokerDto"] = {
  professional_name: "Ana Exemplo",
  creci: { number: "00000", state: "GO", is_company: false },
};

const photo = (place: number, caption: string | null = null): Schemas["CataloguePhotoDto"] => ({
  caption,
  images: [
    { url: `/api/catalogue/offers/${offerId}/photos/0193e0a0-0000-7000-8000-00000000000${place}/640`, width: 640, height: 480 },
  ],
});
const cover = photo(1, "Sala");

export const card = (data: Partial<Schemas["CatalogueOfferCardDto"]> = {}): Schemas["CatalogueOfferCardDto"] => ({
  id: offerId,
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Inventado",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Inventado",
  is_reserved: false,
  price_cents: 65_000_000,
  area_unit: "square_meter",
  private_area: "120",
  bedrooms: 3,
  parking_spaces: 2,
  captor,
  cover,
  ...data,
});

export const offer = (data: Partial<Schemas["CatalogueOfferDto"]> = {}): Schemas["CatalogueOfferDto"] => ({
  ...card(),
  accepts_financing: true,
  accepts_exchange: false,
  captor_cities: ["Goiânia", "Trindade"],
  condominium_fee_cents: 48_000,
  property_tax: { amount_cents: 120_000, period: "yearly" },
  description: "Sol da manhã.",
  holds: [],
  is_mine: false,
  offered_on: "2026-12-20",
  photos: [cover, photo(2)],
  request: null,
  ...data,
});

export const request = (data: Partial<Schemas["SentAddressRequestDto"]> = {}): Schemas["SentAddressRequestDto"] => ({
  id: "0193e0a0-0000-7000-8000-0000000000e1",
  code: "IM-0042",
  reason: "visit",
  status: "open",
  asked_at: "2026-12-27T15:00:00Z",
  expires_at: "2099-01-03T15:00:00Z",
  opened_on: [],
  offer_id: offerId,
  captor,
  version: 1,
  ...data,
});

export const participation = (data: Partial<Schemas["CatalogueParticipationDto"]> = {}): Schemas["CatalogueParticipationDto"] => ({
  is_open: true,
  is_blocked: false,
  missing: [],
  rules_version: 1,
  accepted_rules_version: 1,
  has_offers: false,
  partner_whatsapp: "+5562999990000",
  version: 1,
  ...data,
});

export const refuse = (status: number, code: string, message = "Recusado", headers: Record<string, string> = {}) =>
  HttpResponse.json({ error: { code, field: null, message } }, { status, headers });
export const notFound = () => refuse(404, "not_found", "Não encontrado");

/** The participation of the account. `waiting` is the number in "Pedidos de endereço". */
export function serveParticipation(given: Partial<Schemas["CatalogueParticipationDto"]> = {}, waiting = 0) {
  server.use(
    http.get("*/api/catalogue/participation", () => HttpResponse.json({ data: participation(given) })),
    http.get("*/api/catalogue/notices", () =>
      HttpResponse.json({ data: { lines: [], offers_to_confirm: 0, waiting_requests: waiting } }),
    ),
  );
}

export function renderCatalogue(ui: React.ReactNode, { permissions = ["workspace:write", "property:read"], catalogue_enabled = true } = {}) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false }, mutations: { networkMode: "always" } });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, {
    id: "pessoa-bruno",
    name: "Bruno Inventado",
    properties_enabled: true,
    catalogue_enabled,
    workspace: { id: "conta", role: "owner", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "owner", kind: "individual" }],
  });
  return {
    client,
    ...render(
      <QueryClientProvider client={client}>
        <main>{ui}</main>
        <Toaster />
      </QueryClientProvider>,
    ),
  };
}
