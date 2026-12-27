import { QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { flat } from "@/features/properties/shared/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { ReceivedRequest, SentRequest } from "../api/use-requests";

type Schemas = components["schemas"];

export const propertyId = "0193e0a0-0000-7000-8000-0000000000f1";
export const offerId = "0193e0a0-0000-7000-8000-0000000000e1";

export const received = (data: Partial<ReceivedRequest> = {}): ReceivedRequest => ({
  id: "0193e0a0-0000-7000-8000-000000000001",
  code: "IM-0042",
  property_id: propertyId,
  property_title: "Apartamento de 3 quartos, Setor Inventado",
  asker_name: "Bruno Inventado",
  asker_creci: "GO 11111",
  asker_whatsapp: "+5562999990000",
  is_asker_erased: false,
  reason: "customer",
  status: "open",
  asked_at: "2026-12-27T17:05:00Z",
  expires_at: "2099-01-03T17:05:00Z",
  opened_on: [],
  version: 1,
  ...data,
});

export const sent = (data: Partial<SentRequest> = {}): SentRequest => ({
  id: "0193e0a0-0000-7000-8000-000000000011",
  code: "IM-0077",
  offer_id: offerId,
  captor: { professional_name: "Ana Exemplo", creci: { number: "00000", state: "GO", is_company: false } },
  reason: "visit",
  status: "open",
  asked_at: "2026-12-27T17:05:00Z",
  expires_at: "2099-01-03T17:05:00Z",
  opened_on: [],
  version: 1,
  ...data,
});

export const refuse = (status: number, code = status === 404 ? "not_found" : "internal_error", message = "Erro", field: string | null = null) =>
  HttpResponse.json({ error: { code, field, message } }, { status });

export const ownProperty: Schemas["PropertyDto"] = {
  ...flat,
  id: propertyId,
  street: "Rua Inventada",
  number: "10",
  complement: null,
  block: "B",
  unit: "302",
  floor: 3,
  condominium_name: "Residencial Exemplo",
  district: "Setor Inventado",
  city: "Goiânia",
  state: "GO",
  zip_code: "74000000",
  private_notes: "Chave com o porteiro",
};

const isShown = (asked: string | null, status: Schemas["AddressRequestStatusDto"]) =>
  !asked || (asked === "closed" ? !["open", "released"].includes(status) : asked === status);

/** An API with memory. `written` has what each action sent, in order. */
export function serveRequests({
  receivedOnes = [],
  sentOnes = [],
  property = {},
}: { receivedOnes?: ReceivedRequest[]; sentOnes?: SentRequest[]; property?: Partial<Schemas["PropertyDto"]> } = {}) {
  const api = { received: receivedOnes, sent: sentOnes, written: [] as { action: string; body: unknown }[], lists: [] as string[] };
  const listOf = (request: Request, rows: { status: Schemas["AddressRequestStatusDto"] }[]) => {
    const { pathname, searchParams, search } = new URL(request.url);
    api.lists.push(pathname + search);
    const found = rows.filter(({ status }) => isShown(searchParams.get("situation"), status));
    const page = Number(searchParams.get("page") ?? 1);
    return { data: found.slice((page - 1) * 20, page * 20), meta: { page, per_page: 20, total: found.length } };
  };
  const waiting = () => api.received.filter(({ status }) => status === "open").length;
  const answers: Record<string, (body: Schemas["ReleaseCatalogueAddressBody"]) => Partial<ReceivedRequest>> = {
    release: () => ({ status: "released", released_until: "2099-01-26" }),
    refuse: () => ({ status: "refused", answered_at: "2026-12-28T12:00:00Z" }),
    end: () => ({ status: "ended", end_cause: "captor", ended_at: "2027-01-10T12:00:00Z" }),
  };
  server.use(
    http.get("*/api/catalogue/requests/received", ({ request }) =>
      HttpResponse.json({ ...listOf(request, api.received), waiting: waiting() }),
    ),
    http.get("*/api/catalogue/requests/sent", ({ request }) => HttpResponse.json(listOf(request, api.sent))),
    http.get("*/api/catalogue/notices", () =>
      HttpResponse.json({ data: { offers_to_confirm: 0, waiting_requests: waiting(), lines: [] } }),
    ),
    http.get("*/api/catalogue/participation", () =>
      HttpResponse.json({
        data: {
          ...{ is_open: true, is_blocked: false, missing: [], rules_version: 1, accepted_rules_version: 1 },
          ...{ has_offers: true, partner_whatsapp: "+5562999991111", version: 1 },
        },
      }),
    ),
    http.get("*/api/properties/:id", () => HttpResponse.json({ data: { ...ownProperty, ...property } })),
    http.post("*/api/catalogue/requests/:id/:action", async ({ params, request }) => {
      const action = String(params.action);
      const body = (await request.json()) as Schemas["ReleaseCatalogueAddressBody"];
      api.written.push({ action, body });
      const isMine = ({ id }: { id: string }) => id === params.id;
      const found = [...api.received, ...api.sent].find(isMine);
      if (!found || found.version !== body.version) return refuse(409, "conflict", "Mudou");
      const next = { version: found.version + 1 };
      if (action === "withdraw") {
        api.sent = api.sent.map((one) => (isMine(one) ? { ...one, ...next, status: "withdrawn" as const } : one));
        return HttpResponse.json({ data: api.sent.find(isMine) });
      }
      api.received = api.received.map((one) => (isMine(one) ? { ...one, ...next, ...answers[action]?.(body) } : one));
      return HttpResponse.json({ data: api.received.find(isMine) });
    }),
  );
  return api;
}

export function renderCatalogue(
  ui: React.ReactNode,
  { permissions = ["workspace:write", "property:read"], catalogue_enabled = true, searchParams = "" } = {},
) {
  const client = createQueryClient();
  client.setDefaultOptions({ ...client.getDefaultOptions(), queries: { retry: false } });
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, {
    id: "pessoa-ana",
    name: "Ana Exemplo",
    email: "ana@exemplo.com",
    phone: "+5511912345678",
    properties_enabled: true,
    ...(catalogue_enabled && { catalogue_enabled }),
    workspace: { id: "conta", role: "owner", permissions },
    workspaces: [{ id: "conta", name: "Conta Exemplo", role: "owner", kind: "individual" }],
  });
  return {
    client,
    ...render(
      <NuqsTestingAdapter hasMemory searchParams={searchParams}>
        <QueryClientProvider client={client}>
          {ui}
          <Toaster />
        </QueryClientProvider>
      </NuqsTestingAdapter>,
    ),
  };
}
