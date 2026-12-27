import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it } from "vitest";
import { DeparturesBlock } from "@/features/customers/agenda/components/home-blocks";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { ErasureToConfirm } from "../api/use-record";
import { MemberDeparturesPage } from "./member-departures-page";

const bia: ErasureToConfirm = {
  contact_id: "bia",
  customer_name: "Bia Inventada",
  departure_id: "saida",
  broker_name: "Caio Teste",
  left_on: "2026-12-20",
};
const gone: ErasureToConfirm = { ...bia, contact_id: "outro", customer_name: null };
const items: components["schemas"]["ErasureItemsDto"] = {
  properties: [{ id: "casa", code: "IM-0001", title: "Casa", is_removed: false, has_left: false, has_other_owners: false }],
  erased_property_authorizations: [],
  erased_rental_files: [],
  leaving_units: [],
  kept_property_authorizations: [],
  kept_property_files: [],
  kept_property_photos: [],
};
const refuse = (status: number, code: string) =>
  HttpResponse.json({ error: { code, field: null, message: "x" } }, { status });

let rows: ErasureToConfirm[];
let copies: ErasureToConfirm[];
let reads: number;
let sent: { id: unknown; body: unknown }[];
let read: () => Response;
let answer: (id: unknown) => Response;

beforeEach(() => {
  rows = [bia, gone];
  copies = [];
  reads = 0;
  sent = [];
  read = () => HttpResponse.json({ data: rows, waits_for_property_copy: copies });
  answer = (id) => {
    rows = rows.filter(({ contact_id }) => contact_id !== id);
    return new HttpResponse(null, { status: 204 });
  };
  server.use(
    http.get("*/api/member-departures/erasures-to-confirm", () => {
      reads++;
      return read();
    }),
    http.get("*/api/member-departures", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("*/api/broker-requests", () => HttpResponse.json({ data: [] })),
    http.get("*/api/contacts/:id/erasure-items", () => HttpResponse.json({ data: items })),
    http.post("*/api/contacts/:id/erasure-items", async ({ request, params }) => {
      sent.push({ id: params.id, body: await request.json() });
      return answer(params.id);
    }),
  );
});

const open = (permissions = ["customer:read", "customer:manage"], kind: "agency" | "individual" = "agency") =>
  renderSignedIn(<><MemberDeparturesPage /><Toaster /></>, permissions, kind);
const region = async () => within(await screen.findByRole("region", { name: "Esperam a sua conferência" }));
async function sheet(name: RegExp) {
  await userEvent.click((await region()).getByRole("button", { name }));
  return within(await screen.findByRole("dialog", { name: "Conferir o que será apagado" }));
}
async function confirm(dialog: Awaited<ReturnType<typeof sheet>>) {
  await userEvent.type(await dialog.findByLabelText("Senha atual"), "senha inventada");
  await userEvent.click(dialog.getByRole("button", { name: "Confirmar e apagar" }));
}

it.each([
  ["with the copy still there", "bia", /^Conferir: Bia Inventada, que saiu com Caio Teste em 20\/12\/2026/, /^Pedido para apagar os dados de Bia Inventada, que saiu com Caio Teste em 20\/12\/2026\./, /a cópia que ficou na imobiliária é apagada/],
  ["after the term, by the broker and the day", "outro", /^Conferir: um cliente, que saiu com Caio Teste em 20\/12\/2026/, /^Pedido para apagar os dados de um cliente, que saiu com Caio Teste em 20\/12\/2026\./, /já foi apagado, porque o prazo acabou.*O imóvel que é só dele perde os dados, as fotos e os arquivos\./],
])("confirms what leaves of the properties %s, and the row goes away", async (_, id, button, who, effect) => {
  open();
  const dialog = await sheet(button);
  expect(await dialog.findByText(who)).toBeInTheDocument();
  expect(dialog.getByText("IM-0001, Casa")).toBeInTheDocument();
  expect(dialog.getByRole("button", { name: "Confirmar e apagar" })).toHaveAccessibleDescription(effect);
  await confirm(dialog);
  expect(await screen.findByText("Confirmado. Os dados são apagados em seguida.")).toBeInTheDocument();
  expect(sent).toEqual([
    { id, body: { current_password: "senha inventada", erased_property_ids: ["casa"], erased_authorization_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [] } },
  ]);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect((await region()).getAllByRole("listitem")).toHaveLength(1);
  await waitFor(() => expect(screen.getByRole("heading", { name: "Esperam a sua conferência" })).toHaveFocus());
});

it("takes the whole list away with the last one, and the focus goes to the title of the page", async () => {
  rows = [bia];
  open();
  await confirm(await sheet(/Bia/));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Esperam a sua conferência" })).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
});

it("shows nothing when nobody waits", async () => {
  rows = [];
  open();
  expect(await screen.findByText("Ninguém saiu")).toBeInTheDocument();
  expect(screen.queryByText("Esperam a sua conferência")).not.toBeInTheDocument();
});

it("offers another try when the list does not load", async () => {
  read = () => refuse(422, "x");
  open();
  const list = await region();
  expect(await list.findByText("Não foi possível carregar o que espera a sua conferência.")).toBeInTheDocument();
  read = () => HttpResponse.json({ data: rows, waits_for_property_copy: copies });
  await userEvent.click(list.getByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByRole("heading", { name: "Apagar os dados de Bia Inventada" })).toBeInTheDocument();
});

it.each([
  ["a broker", ["customer:read"], "agency" as const],
  ["an individual account", ["customer:read", "customer:manage"], "individual" as const],
])("reads nothing for %s", async (_, permissions, kind) => {
  open(permissions, kind);
  expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
  expect(reads).toBe(0);
});

it("only says which ones wait for the copy of a property, with nothing to confirm", async () => {
  rows = [];
  copies = [bia, { ...gone, broker_name: null }];
  open();
  const shown = within(await screen.findByRole("region", { name: "Esperam a cópia de um imóvel" }));
  const line = shown.getByRole("button", { name: "Esperam a cópia de um imóvel 2 clientes. Você não precisa fazer nada.", expanded: false });
  expect(shown.queryByRole("listitem")).not.toBeInTheDocument();
  await userEvent.click(line);
  expect(shown.getByText(/Pode demorar se o imóvel tiver uma locação em vigor\. Você não precisa fazer nada\.$/)).toBeInTheDocument();
  expect(shown.getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
    "Apagar os dados de Bia Inventadasaiu com Caio Teste em 20/12/2026.",
    "Apagar os dados de um clientesaiu com um corretor em 20/12/2026.O cadastro dele já foi apagado, porque o prazo acabou.",
  ]);
  expect(shown.getAllByRole("button")).toEqual([line]);
  expect(screen.queryByRole("region", { name: "Esperam a sua conferência" })).not.toBeInTheDocument();
});

it("takes the line of the first page away with the last answer", async () => {
  rows = [bia];
  server.use(
    http.get("*/api/owner-notices", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 }, waiting_in_departures: { customer_requests: 0, erasures_to_confirm: rows.length, deals_to_answer: 0 } }),
    ),
  );
  renderSignedIn(<><DeparturesBlock /><MemberDeparturesPage /></>, ["customer:read", "customer:manage"], "agency");
  expect(await screen.findByRole("region", { name: "Esperam por você em Quem saiu (1)" })).toBeInTheDocument();
  await confirm(await sheet(/Bia/));
  await waitFor(() => expect(screen.queryByRole("region", { name: /^Esperam por você/ })).not.toBeInTheDocument());
});
