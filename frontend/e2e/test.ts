import { test as base, type Page, type Request } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { outsideContract, successOf } from "../test/contract";
import { waitsForWhatOpens } from "./just-opened";

/** The success of the contract, for a simulation that answers for more than one route. */
export const successStatus = (request: Request) => successOf({ method: request.method(), url: request.url() });

export const owner: components["schemas"]["CurrentUserDto"] = {
  id: "0193e0a0-0000-7000-8000-000000000001",
  name: "Ana Exemplo",
  email: "ana@exemplo.com",
  phone: "+5511912345678",
  agency_creation_enabled: false,
  departures_enabled: false,
  properties_enabled: false,
  can_register_properties: false,
  developments_enabled: false,
  development_units_enabled: false,
  rental_months_enabled: false,
  rental_fees_enabled: false,
  contract_templates_enabled: false,
  workspaces: [
    { id: "0193e0a0-0000-7000-8000-000000000002", name: "Conta Teste", kind: "individual", role: "owner", is_suspended: false },
  ],
  workspace: {
    id: "0193e0a0-0000-7000-8000-000000000002",
    role: "owner",
    permissions: [
      "workspace:write",
      "member:write",
      "member:read",
      "audit:read",
      "billing:read",
      "finance:access",
      "finance:manage",
      "customer:read",
      "customer:write",
      "customer:document",
      "customer:manage",
      "deal:close",
    ],
  },
};

export const financeBooks: components["schemas"]["BookDto"][] = [
  { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: [] },
  { id: "pessoal", name: "Pessoal", kind: "personal", version: 1, member_ids: [] },
];

export const test = base.extend({
  context: async ({ context }, provide) => {
    // Changes the `press` of Playwright: Enter and Space wait for a question or a sheet that has just opened, and Escape for the layer on top.
    waitsForWhatOpens(context);
    const outside = new Set<string>();
    context.on("response", (response) => {
      const request = response.request();
      const found = outsideContract({ method: request.method(), url: request.url() }, response.status());
      if (found) outside.add(found);
    });
    await context.route("**/api/me", (route) => route.fulfill({ json: { data: owner } }));
    await context.route("**/api/finance/books", (route) => route.fulfill({ json: { data: financeBooks } }));
    await context.route("**/api/finance/charge-notices?*", (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] } }),
    );
    await context.route("**/api/finance/commissions?*", (route) =>
      route.fulfill({
        json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: { to_review: 0, issues: 0 } },
      }),
    );
    await context.route(/\/api\/(follow-ups|contacts|contacts\/birthdays|deals|stages|labels)(\?.*)?$/, (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
    );
    await context.route("**/api/me/rule-acceptances?*", (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
    );
    await context.route("**/api/me/requests-to-answer?*", (route) =>
      route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
    );
    await context.route("**/api/assistant", (route) =>
      route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } }),
    );
    await provide(context);
    if (outside.size > 0) throw new Error(`A simulation is not like the API:\n${[...outside].join("\n")}`);
  },
});

export async function asAgency(page: Page) {
  const workspaces = owner.workspaces?.map((account) => ({ ...account, name: "Imobiliária Exemplo", kind: "agency" }));
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, workspaces } } }));
}

export { expect } from "@playwright/test";
