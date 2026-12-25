import { http, HttpResponse } from "msw";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const bia = { contact_id: "0193e0a0-0000-7000-8000-0000000000b1", name: "Bia Inventada" };
export const caio = { contact_id: "0193e0a0-0000-7000-8000-0000000000b2", name: "Caio Teste" };
const whatsapp = "+5562999990000";

export const stages: Schemas["StageDto"][] = [
  { id: "novo", name: "Novo", kind: "new" },
  { id: "visita", name: "Visita", kind: "open" },
  { id: "documentacao", name: "Papelada", kind: "documentation" },
  { id: "fechado", name: "Fechado", kind: "closed" },
  { id: "perdido", name: "Perdido", kind: "lost" },
];

export const lead: Schemas["LeadDto"] = {
  id: "interesse-1",
  version: 2,
  contact_id: bia.contact_id,
  deal_id: "negocio",
  intent: "buy",
  source: "ad",
  campaign: "Campanha de verão",
  utm_source: "rede-social",
  down_payment_cents: 5_000_000,
  message: "Quero visitar no sábado.",
  received_at: "2026-12-01T15:00:00Z",
};

export const openDeal: Schemas["DealDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 4,
  stage_id: "visita",
  property_title: "Apartamento Exemplo",
  development: "Residencial Inventado",
  floor_plan: null,
  property_use: "residential",
  property_type: "Apartamento",
  value_cents: 35_000_000,
  fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
  contract_url: null,
  description: null,
  due_on: null,
  assignees: [{ id: "membro-ana", name: "Ana Exemplo" }],
  labels: [],
  is_link_unavailable: false,
  leads: [lead],
  erasure_request_ids: [],
  missing: {
    deal: ["fee"],
    contacts: [{ contact_id: bia.contact_id, name: bia.name, fields: ["document", "rg", "address"] }],
  },
  parties: [
    { ...bia, role: "buyer", whatsapp, is_main: true },
    { ...caio, role: "seller", whatsapp, is_main: false },
  ],
  is_late: false,
  stopped_days: null,
  closed_on: null,
  loss_reason: null,
  days_to_close: null,
  external_reference: null,
  created_at: "2026-12-01T15:00:00Z",
  possible_duplicate: false,
  updated_at: "2026-12-01T15:00:00Z",
};

export const list = <Row,>(data: Row[], total = data.length) =>
  HttpResponse.json({ data, meta: { page: 1, per_page: 20, total } });

export const refuse = (status: number, code = "error", field: string | null = null, message = "Erro") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

export function serveDeal(deal: () => Schemas["DealDto"]) {
  server.use(
    http.get("*/api/deals/:id", () => HttpResponse.json({ data: deal() })),
    http.get("*/api/deals/:id/timeline", () => list([])),
    http.get("*/api/deals/:id/checklist", () => HttpResponse.json({ data: [] })),
    http.get("*/api/follow-ups", () => list([])),
    http.get("*/api/labels", () => HttpResponse.json({ data: [] })),
    http.get("*/api/stages", () => HttpResponse.json({ data: stages })),
    http.get("*/api/contact-documents", () => HttpResponse.json({ data: [] })),
  );
}
