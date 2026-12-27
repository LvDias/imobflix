import { http, HttpResponse } from "msw";
import { QueryClientProvider } from "@tanstack/react-query";
import { render, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createQueryClient } from "@/components/shared/providers";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const flat: Schemas["PropertyDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  version: 3,
  code: "IM-0042",
  status: "available",
  title: "Apartamento de 3 quartos, Setor Bueno",
  automatic_title: "Apartamento de 3 quartos, Setor Bueno",
  title_is_manual: false,
  purpose: "sale",
  category: "apartment",
  sale_price_cents: 65_000_000,
  accepts_financing: true,
  accepts_exchange: null,
  rent_cents: null,
  guarantees: [],
  available_from: null,
  condominium_fee_cents: 48_000,
  property_tax_cents: 120_000,
  property_tax_period: "yearly",
  monthly_total_cents: null,
  private_area: "82.5",
  total_area: "95",
  total_area_unit: "square_meter",
  bedrooms: 3,
  suites: 1,
  bathrooms: 2,
  parking_spaces: 2,
  rooms: null,
  floors: null,
  floor: 0,
  built_in: 2015,
  furnished: false,
  private_bathroom: null,
  condominium_name: "Residencial Inventado",
  zip_code: "74000000",
  street: "Rua Inventada",
  number: "10",
  complement: null,
  block: "B",
  unit: "302",
  district: "Setor Bueno",
  city: "Goiânia",
  state: "GO",
  reference_points: ["A 200 m do parque"],
  description: "Sol da manhã.\nVaranda.",
  private_notes: "Combinar a visita antes.",
  missing: [],
  can_manage: true,
  has_price_history: true,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-20T15:00:00Z",
};

export const teamListing: Schemas["PropertyListingDto"] = {
  belongs_to: "agency",
  captor: { name: "Caio Exemplo" },
  is_captor: false,
  sees_everything: false,
  can_edit: false,
  can_change_captor: false,
};

// What the whole team of an agency reads of `flat`.
export const flatOverview: Schemas["PropertyOverviewDto"] = {
  id: flat.id,
  code: flat.code,
  status: flat.status,
  title: flat.title,
  purpose: flat.purpose,
  category: flat.category,
  sale_price_cents: flat.sale_price_cents,
  accepts_financing: flat.accepts_financing,
  guarantees: [],
  condominium_fee_cents: flat.condominium_fee_cents,
  property_tax_cents: flat.property_tax_cents,
  property_tax_period: flat.property_tax_period,
  private_area: flat.private_area,
  total_area: flat.total_area,
  total_area_unit: flat.total_area_unit,
  bedrooms: flat.bedrooms,
  floor: flat.floor,
  condominium_name: flat.condominium_name,
  district: flat.district,
  city: flat.city,
  state: flat.state,
  description: flat.description,
  listing: teamListing,
};

export const summary = (data: Partial<Schemas["PropertySummaryDto"]> = {}): Schemas["PropertySummaryDto"] => ({
  id: flat.id,
  code: flat.code,
  status: "available",
  title: flat.title,
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
  sale_price_cents: 65_000_000,
  private_area: "82",
  total_area_unit: "square_meter",
  bedrooms: 3,
  parking_spaces: 2,
  updated_at: flat.updated_at,
  is_new_arrival: false,
  ...data,
});

export const places: Schemas["PropertyPlaceDto"][] = [
  { state: "GO", city: "Goiânia", districts: ["Centro", "Setor Bueno"] },
  { state: "SP", city: "São Paulo", districts: ["Mooca"] },
];

export const list = <Row,>(data: Row[], total = data.length, page = 1) =>
  HttpResponse.json({ data, meta: { page, per_page: 20, total } });

export const refuse = (status: number, message = "Erro", field: string | null = null, code = "error") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

export const servePlaces = () => server.use(http.get("*/api/properties/places", () => HttpResponse.json({ data: places })));

export const broker = ["property:read", "property:write"];

export function renderSignedIn(
  ui: React.ReactNode,
  permissions = broker,
  properties_enabled = true,
  developments_enabled = false,
  kind: "individual" | "agency" = "individual",
  // In an agency the API does not take a new property yet.
  can_register_properties = kind === "individual" && properties_enabled && permissions.includes("property:write"),
  development_units_enabled = false,
) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  client.setQueryData(currentUserKey, {
    id: "pessoa-ana",
    name: "Ana Exemplo",
    email: "ana@exemplo.com",
    phone: "+5511912345678",
    properties_enabled,
    can_register_properties,
    developments_enabled,
    development_units_enabled,
    rental_months_enabled: false,
    rental_fees_enabled: false,
    workspace: { id: "conta", role: "broker", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "broker", kind }],
  });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  const wrapper = ({ children }: { children: React.ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { ...render(ui, { wrapper }), client };
}

/** A block of the record starts as a closed row. */
export async function openRow(region: HTMLElement) {
  const [toggle] = within(region).queryAllByRole("button", { expanded: false });
  if (toggle?.hasAttribute("aria-labelledby")) await userEvent.click(toggle);
  return region;
}
