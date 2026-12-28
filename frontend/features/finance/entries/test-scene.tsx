import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { Activity } from "react";
import { expect, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { successOf } from "@/test/contract";
import { server } from "@/test/server";
import { EntriesPage } from "./components/entries-page";

type Schemas = components["schemas"];

export const idOf = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
export const marketing = idOf(1);
export const people = idOf(2);
export const sales = idOf(3);
export const partners = idOf(4);
export const contributions = idOf(5);
export const company = idOf(6);
export const otherIncome = idOf(7);
export const account = idOf(8);
export const card = idOf(9);
export const proLabore = idOf(10);
export const personalAccount = idOf(11);

const category = (id: string, name: string, group: Schemas["EntryGroupDto"]) => ({ id, name, group, version: 1 });

const catalogs: Record<string, Schemas["CatalogDto"]> = {
  empresa: {
    accounts: [{ id: account, name: "Banco Exemplo", version: 1 }],
    cards: [{ id: card, name: "Cartão Azul", limit: 100_000, closing_day: 5, due_day: 12, version: 1 }],
    categories: [
      category(marketing, "Marketing", "expense"),
      category(people, "Pessoas", "expense"),
      category(sales, "Vendas diretas", "income"),
      category(partners, "Retiradas dos sócios", "withdrawal"),
      category(contributions, "Aportes dos sócios", "contribution"),
    ],
    subcategories: [{ id: proLabore, name: "Pró-labore", category: people, version: 1 }],
    ids_with_entries: [],
  },
  pessoal: {
    accounts: [{ id: personalAccount, name: "Banco Pessoal", version: 1 }],
    cards: [],
    categories: [category(company, "Empresa", "expense"), category(otherIncome, "Outras receitas", "income")],
    subcategories: [],
    ids_with_entries: [],
  },
};

export const allBooks: Schemas["BookDto"][] = [
  { id: "empresa", name: "Imobiliária Exemplo", kind: "business", version: 1, member_ids: null },
  { id: "pessoal", name: "Pessoal Exemplo", kind: "personal", version: 1, member_ids: null },
];

export const entryOf = (id: string, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id,
  version: 3,
  date: "2026-12-10",
  description: `Lançamento ${id}`,
  group: "expense",
  category: { id: marketing, name: "Marketing" },
  payment_method: "pix",
  amount: 50_000,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});

export type Sent = { method: string; path: string; body: Record<string, unknown> | null; query: string };

const failed = { code: "internal", message: "x" };

export const scene = {
  books: allBooks,
  catalogs,
  entries: [] as Schemas["EntryDto"][],
  total: undefined as number | undefined,
  totals: {} as Partial<Schemas["EntryTotalsDto"]>,
  transfer: undefined as Schemas["TransferDto"] | undefined,
  refusal: undefined as { status: number; code: string; message: string; field?: string } | undefined,
  removed: 1,
  heldCatalog: undefined as Promise<void> | undefined,
  sent: [] as Sent[],
  searches: [] as URLSearchParams[],
  transferReads: 0,
};

export function resetScene() {
  Object.assign(scene, {
    books: allBooks,
    catalogs: structuredClone(catalogs),
    entries: [entryOf("a"), entryOf("b")],
    total: undefined,
    totals: { expense: 100_000 },
    transfer: undefined,
    refusal: undefined,
    removed: 1,
    heldCatalog: undefined,
    sent: [],
    searches: [],
    transferReads: 0,
  });
}

const noTotals = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };

function answerTo(path: string, body: Record<string, unknown> | null) {
  if (path.endsWith("/settlement") || /entries\/[^/]+$/.test(path)) return entryOf("salvo", { ...body } as never);
  if (path.endsWith("/entries")) return [entryOf("salvo", { date: String(body?.date) })];
  return scene.transfer ?? {};
}

const write = async ({ request }: { request: Request }) => {
  const url = new URL(request.url);
  const text = await request.text();
  const body = text ? JSON.parse(text) : null;
  const path = url.pathname.replace("/api/finance/", "");
  scene.sent.push({ method: request.method, path, body, query: url.search });
  if (scene.refusal) {
    const { status, ...error } = scene.refusal;
    return HttpResponse.json({ error }, { status });
  }
  if (request.method === "DELETE") {
    return HttpResponse.json({ data: Array.from({ length: scene.removed }, (_, index) => entryOf(String(index))) });
  }
  return HttpResponse.json({ data: answerTo(path, body) }, { status: successOf(request) });
};

export function openEntries(search = "?livro=empresa&ano=2026&mes=12") {
  const base = "*/api/finance";
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({ data: { id: "ana", workspace: { id: "w", role: "owner", permissions: ["finance:access", "finance:manage"] } } }),
    ),
    http.get(`${base}/books`, () => HttpResponse.json({ data: scene.books })),
    http.get(`${base}/books/:book/catalog`, async ({ params }) => {
      if (params.book === "pessoal") await scene.heldCatalog;
      const data = scene.catalogs[String(params.book)];
      return data ? HttpResponse.json({ data }) : HttpResponse.json({ error: failed }, { status: 500 });
    }),
    http.get(`${base}/books/:book/entries`, ({ request }) => {
      const { searchParams } = new URL(request.url);
      scene.searches.push(searchParams);
      return HttpResponse.json({
        data: scene.entries,
        meta: { page: Number(searchParams.get("page")), per_page: 20, total: scene.total ?? scene.entries.length },
        totals: { ...noTotals, ...scene.totals },
      });
    }),
    http.get(`${base}/books/:book/entries/:id`, ({ params }) => {
      const data = scene.entries.find(({ id }) => id === params.id);
      return data ? HttpResponse.json({ data }) : HttpResponse.json({ error: failed }, { status: 404 });
    }),
    http.get(`${base}/books/:book/entries/:id/invoice`, () =>
      HttpResponse.json({
        data: {
          current: { closing_on: "2027-01-05", due_on: "2027-01-12" },
          previous: { closing_on: "2026-12-05", due_on: "2026-12-12" },
          next: { closing_on: "2027-02-05", due_on: "2027-02-12" },
        },
      }),
    ),
    http.get(`${base}/transfers/:id`, () => {
      scene.transferReads += 1;
      return scene.transfer
        ? HttpResponse.json({ data: scene.transfer })
        : HttpResponse.json({ error: { code: "forbidden", message: "Recusado" } }, { status: 403 });
    }),
    http.post(`${base}/*`, write),
    http.put(`${base}/*`, write),
    http.delete(`${base}/*`, write),
  );
  const client = createQueryClient();
  const at = (mode: "visible" | "hidden") => (
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <Activity mode={mode}>
          <EntriesPage />
        </Activity>
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>
  );
  const { rerender } = render(at("visible"));
  // Next hides the page left behind, and shows the same one on the way back.
  return { client, leave: () => rerender(at("hidden")), comeBack: () => rerender(at("visible")) };
}

export const atWidth = (wide: boolean) =>
  vi.spyOn(window, "matchMedia").mockImplementation(
    () => Object.assign(new EventTarget(), { matches: wide }) as unknown as MediaQueryList,
  );

// The main button of a step waits for a moment, against a double press.
export const press = async (name: string | RegExp) => {
  await waitFor(async () => expect(await screen.findByRole("button", { name })).toBeEnabled());
  await userEvent.click(screen.getByRole("button", { name }));
};
export const type = async (label: string | RegExp, value: string) => {
  const field = await screen.findByLabelText(label);
  await userEvent.clear(field);
  if (value) await userEvent.type(field, value);
};
export const choose = async (label: string | RegExp, option: string) =>
  userEvent.selectOptions(await screen.findByLabelText(label), option);
