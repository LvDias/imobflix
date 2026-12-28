import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, expect, test, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { ImportPage } from "./import-page";

type Schemas = components["schemas"];

vi.mock("next/navigation", async (original) => ({
  ...(await original<object>()),
  usePathname: () => "/financeiro/importar",
  useRouter: () => ({ push: vi.fn() }),
}));

const bank = { id: "banco", name: "Banco Exemplo" };
const entry = (number: number, more: Partial<Schemas["ImportedEntryDto"]> = {}): Schemas["ImportedEntryDto"] => ({
  id: `entrada-${number}`,
  date: "2026-12-10",
  description: `Linha ${number}`,
  amount: 1_000 * number,
  brings_money_in: false,
  goes_back_to: null,
  blocked_by: null,
  ...more,
});

const scene = {
  isOn: true,
  hasFees: false,
  imports: [] as Schemas["ConfirmedImportDto"][],
  items: [] as Schemas["ImportedEntryDto"][],
  undoings: 0,
  undo: undefined as (() => Response) | undefined,
};

beforeEach(() => {
  Object.assign(scene, {
    isOn: true,
    hasFees: false,
    imports: [
      { id: "nova", account: bank, confirmed_at: "2026-12-22T17:32:00Z", entries: 2, settled_entries: 1, undone_at: null },
      { id: "velha", account: bank, confirmed_at: "2026-12-01T12:00:00Z", entries: 1, settled_entries: 0, undone_at: "2026-12-02T12:00:00Z" },
    ],
    items: [
      entry(1),
      entry(2, { brings_money_in: true }),
      entry(3, { description: "Comissão da casa", goes_back_to: { date: "2026-11-10", amount: 5_000, account: null } }),
    ],
    undoings: 0,
    undo: undefined,
  });
});

function open() {
  const base = "*/api/finance/books";
  const ofBook = (data: object) => HttpResponse.json({ data });
  server.use(
    http.get("*/api/me", () =>
      ofBook({
        id: "ana",
        ...(scene.isOn && { undo_import_enabled: true }),
        rental_fees_enabled: scene.hasFees,
        workspace: { id: "w", role: "owner", permissions: ["finance:access"] },
      }),
    ),
    http.get(base, () => ofBook([{ id: "empresa", name: "Empresa", kind: "business", version: 1, member_ids: null }])),
    http.get(`${base}/:book/catalog`, () =>
      ofBook({ accounts: [{ ...bank, version: 1 }], cards: [], categories: [], subcategories: [], ids_with_entries: [] }),
    ),
    http.get(`${base}/:book/confirmed-imports`, () =>
      HttpResponse.json({ data: scene.imports, meta: { page: 1, per_page: 20, total: scene.imports.length } }),
    ),
    http.get(`${base}/:book/confirmed-imports/:id`, ({ params }) =>
      ofBook({ ...scene.imports.find(({ id }) => id === params.id), items: scene.items }),
    ),
    http.post(`${base}/:book/confirmed-imports/:id/undoing`, ({ params }) => {
      scene.undoings += 1;
      if (scene.undo) return scene.undo();
      scene.imports = scene.imports.map((one) => (one.id === params.id ? { ...one, undone_at: "2026-12-23T12:00:00Z" } : one));
      return ofBook(scene.imports[0]);
    }),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams="?livro=empresa" hasMemory>
        <ImportPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const openSheet = async () => {
  await userEvent.click(await screen.findByRole("button", { name: "Desfazer importação de Banco Exemplo, 22/12/2026 14:32" }));
  return screen.findByRole("dialog", { name: "Desfazer importação" });
};

test("nothing of it shows while it is off", async () => {
  scene.isOn = false;
  open();
  expect(await screen.findByRole("heading", { name: "Escolha o extrato" })).toBeInTheDocument();
  await screen.findByLabelText("Conta bancária");
  expect(screen.queryByRole("heading", { name: "Importações feitas" })).not.toBeInTheDocument();
});

test("an import shows what leaves and what waits again, and is undone once", async () => {
  open();
  expect(await screen.findByText("Desfeita em 02/12/2026 09:00")).toBeInTheDocument();
  expect(screen.getByText("22/12/2026 14:32 · 2 lançamentos importados e 1 lançamento efetivado")).toBeInTheDocument();
  expect(screen.getByText(/^As importações antigas, de antes desta lista,/)).toBeInTheDocument();
  const sheet = await openSheet();
  const cancelled = await within(sheet).findByRole("region", { name: "Vão para Cancelado (2)" });
  expect(within(cancelled).getAllByRole("listitem")).toHaveLength(2);
  const waiting = within(sheet).getByRole("region", { name: "Voltam para Aguardando (1)" });
  expect(waiting).toHaveTextContent(/Volta para 10\/11\/2026, R\$\s50,00, sem conta\./);
  await userEvent.dblClick(within(sheet).getByRole("button", { name: "Desfazer importação" }));
  expect(await screen.findByText("Importação desfeita.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(scene.undoings).toBe(1);
  expect(await screen.findByText("Desfeita em 23/12/2026 09:00")).toBeInTheDocument();
});

test("what changed since then is named, and there is no way to undo", async () => {
  scene.items = [entry(1), entry(2, { blocked_by: "changed" }), entry(3, { blocked_by: "in_transfer" })];
  open();
  const sheet = await openSheet();
  const changed = await within(sheet).findByRole("region", { name: "Mudaram depois da importação (2)" });
  expect(within(changed).getByText("Linha 2")).toBeInTheDocument();
  expect(within(changed).getByText("Foi alterado.")).toBeInTheDocument();
  expect(within(changed).getByText("Está em uma transferência.")).toBeInTheDocument();
  expect(within(sheet).queryByRole("button", { name: "Desfazer importação" })).not.toBeInTheDocument();
});

test("a change while the sheet was open is read again and shown", async () => {
  open();
  const sheet = await openSheet();
  scene.undo = () => {
    scene.items = [entry(1, { blocked_by: "removed" }), entry(2)];
    return HttpResponse.json({ error: { code: "refused", message: "Nada foi desfeito." } }, { status: 409 });
  };
  await userEvent.click(await within(sheet).findByRole("button", { name: "Desfazer importação" }));
  expect(await within(sheet).findByText("Nada foi desfeito.")).toBeInTheDocument();
  expect(await within(sheet).findByText("Foi excluído.")).toBeInTheDocument();
});

test("a long import shows its first entries and then more", async () => {
  scene.items = Array.from({ length: 75 }, (_, index) => entry(index + 1));
  open();
  const sheet = await openSheet();
  const list = await within(sheet).findByRole("region", { name: "Vão para Cancelado (75)" });
  expect(within(list).getAllByRole("listitem")).toHaveLength(10);
  await userEvent.click(within(list).getByRole("button", { name: "Mostrar mais 50" }));
  await userEvent.click(within(list).getByRole("button", { name: "Mostrar mais 15" }));
  expect(within(list).getAllByRole("listitem")).toHaveLength(75);
});

test.each([true, false])("a rental fee that stays confirmed is told only with the rental fees on: %s", async (hasFees) => {
  scene.hasFees = hasFees;
  open();
  const sheet = await openSheet();
  await within(sheet).findByRole("button", { name: "Desfazer importação" });
  expect(within(sheet).queryAllByText(/^Uma taxa de aluguel que você marcou como “Já está no Financeiro”/)).toHaveLength(hasFees ? 1 : 0);
});
