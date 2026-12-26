import { fireEvent } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { onTestFinished } from "vitest";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";

type Schemas = components["schemas"];

export const vip: Schemas["LabelUsageDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000e1",
  name: "VIP",
  color: "blue",
  contacts: 1,
  deals: 0,
};
export const launch: Schemas["LabelUsageDto"] = {
  ...vip,
  id: "0193e0a0-0000-7000-8000-0000000000e2",
  name: "Lançamento",
};

export const bia: Schemas["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: "Bia Inventada",
  whatsapp: "+5562999990000",
  email: "bia@exemplo.com",
  document: { type: "cpf", ending: "25" },
  rg: { ending: "67" },
  rg_issuer: "SSP-GO",
  birth_date: "1985-03-12",
  age: 41,
  marital_status: "married",
  profession: "Arquiteta",
  zip_code: "74000000",
  street: "Rua Exemplo",
  number: "10",
  complement: null,
  district: "Centro",
  city: "Goiânia",
  state: "GO",
  profiles: ["buyer"],
  labels: [{ id: vip.id, name: vip.name, color: vip.color }],
  source: "ad",
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  external_reference: null,
  notes: "Gosta de varanda.",
};

export const summary = (id: string, name: string): Schemas["ContactSummaryDto"] => ({
  id,
  name,
  contact_type: "person",
  whatsapp: "+5562999990000",
  email: null,
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
});

export const list = <Row,>(data: Row[], total = data.length, page = 1) =>
  HttpResponse.json({ data, meta: { page, per_page: 20, total } });

export const refuse = (status: number, message = "Erro", field: string | null = null, code = "error") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

export function serveRecord(contact: () => Schemas["ContactDto"] = () => bia) {
  server.use(
    http.get("*/api/contacts/:id", () => HttpResponse.json({ data: contact() })),
    http.get("*/api/contacts/:id/timeline", () => list([])),
    http.get("*/api/properties/rentals-of/:id", () => list([])),
    http.get("*/api/contacts/:id/arrival", () => HttpResponse.json({ data: null })),
    http.get("*/api/contacts/:id/consents", () => list([])),
    http.get("*/api/follow-ups", () => list([])),
    http.get("*/api/erasure-requests", () => list([])),
    http.get("*/api/deals", () => list([])),
    http.get("*/api/labels", () => HttpResponse.json({ data: [launch, vip] })),
    http.get("*/api/stages", () => HttpResponse.json({ data: [] })),
    http.get("*/api/contact-documents", () => HttpResponse.json({ data: [] })),
  );
}

// The data of the record starts in closed rows: opens them all as soon as they are on the page.
export function openRowsWhenShown() {
  const observer = new MutationObserver(() => {
    const button = [...document.querySelectorAll("button")].find((one) => one.textContent === "Abrir tudo");
    if (!button) return;
    observer.disconnect();
    fireEvent.click(button);
  });
  observer.observe(document.body, { childList: true, subtree: true });
  onTestFinished(() => observer.disconnect());
}
