import { Activity } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { ErasuresPage } from "./erasures-page";
import { list } from "./test-support";

const waiting: ErasureRequest = {
  id: "1",
  status: "open",
  contact_id: "bia",
  contact_name: "Bia Inventada",
  is_contact_removed: false,
  is_only_agency_copy: false,
  broker_id: "caio",
  requested_by_id: "ana",
  created_at: "2026-12-20T15:00:00Z",
  contest_until: "2026-12-30",
  can_contest: false,
  can_attach: false,
  attach_needs_password: true,
  can_cancel: true,
  can_open_document: false,
  can_answer_closing: false,
  closings: [],
  is_late: false,
  nobody_can_answer: false,
  waits_for_answer: false,
  waits_for_property_copy: false,
  items_waiting_since: "2026-12-31T15:00:00Z",
};
const house = { id: "i1", code: "IM-0001", title: "Casa", is_removed: false, has_left: false, has_other_owners: false };
const heading = "O que será apagado de Bia Inventada mudou. Confira para continuar.";
const refuse = (status: number, code: string, message = "x", field: string | null = null) =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let rows: ErasureRequest[];
let properties: (typeof house)[];
let sent: { current_password: string; erased_property_ids: string[] }[];
let read: () => Response;
let answer: () => Response;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-02T12:00:00-03:00") });
  Element.prototype.scrollIntoView = vi.fn();
  rows = [waiting];
  properties = [house, { ...house, id: "i9", code: "IM-0009", has_other_owners: true }];
  sent = [];
  read = () =>
    HttpResponse.json({
      data: {
        properties,
        erased_property_authorizations: [{ ids: ["a1", "a2"], property_id: "i1", code: "IM-0001", is_removed: false, has_left: false, count: 2, signed_files: 0 }],
        erased_rental_files: [],
        leaving_units: [],
        kept_property_files: [],
        kept_property_photos: [],
        kept_property_authorizations: [],
      },
    });
  answer = () => {
    rows = [{ ...waiting, items_waiting_since: null }];
    return new HttpResponse(null, { status: 204 });
  };
  serveMembers([{ ...member("ana", "Ana Exemplo", true), role: "owner" }, member("caio", "Caio Teste")]);
  server.use(
    http.get("*/api/ownership-requests", () => list([], 0)),
    http.get("*/api/owner-notices", () => list([], 0)),
    http.get("*/api/erasure-requests", ({ request }) => (request.url.includes("answerable") ? list([], 1) : list(rows))),
    http.get("*/api/contacts/bia/erasure-items", () => read()),
    http.post("*/api/contacts/bia/erasure-items", async ({ request }) => {
      sent.push((await request.json()) as (typeof sent)[number]);
      return answer();
    }),
  );
});
afterEach(() => vi.useRealTimers());

const open = () =>
  renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <ErasuresPage />
      <Toaster />
    </NuqsTestingAdapter>,
    ["customer:read", "customer:manage"],
    "agency",
  );
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
async function sheet() {
  open();
  await press("Conferir");
  return within(await screen.findByRole("dialog", { name: "Conferir o que será apagado" }));
}
async function send(name = "Confirmar e apagar") {
  await userEvent.type(await screen.findByLabelText("Senha atual"), "senha inventada");
  await press(name);
}

it("says that it waits, since when, and never that the data goes away soon", async () => {
  rows = [{ ...waiting, is_late: true }];
  open();
  expect(await screen.findByRole("heading", { level: 3 })).toHaveAccessibleName(`${heading}, Atrasado`);
  const item = screen.getByRole("listitem");
  expect(item).toHaveTextContent("Enquanto ninguém conferir, nada é apagado. Espera desde 31/12/2026, há 2 dias.");
  expect(item).not.toHaveTextContent("em breve");
});

it.each([
  ["it no longer waits", { items_waiting_since: null }],
  ["the request ended", { status: "cancelled" as const }],
])("asks nothing when %s", async (_, over) => {
  rows = [{ ...waiting, ...over }];
  open();
  await screen.findByRole("heading", { level: 2 });
  expect(screen.queryByRole("button", { name: "Conferir" })).not.toBeInTheDocument();
});

it("does not say which one is late when a closed deal waits too", async () => {
  rows = [{ ...waiting, is_late: true, waits_for_answer: true }];
  open();
  expect(await screen.findByRole("heading", { name: heading })).toBeInTheDocument();
});

it("confirms what is on the screen, and nothing of what stays", async () => {
  const dialog = await sheet();
  expect(await dialog.findByText("IM-0001, Casa")).toBeInTheDocument();
  expect(dialog.getByRole("button", { name: "Confirmar e apagar" })).toHaveAccessibleDescription(
    /Quase tudo é apagado.*só esta pessoa deu é apagada.*apagados em seguida\. Não dá para desfazer\./,
  );
  await send();
  expect(await screen.findByText("Confirmado. Os dados são apagados em seguida.")).toBeInTheDocument();
  expect(sent).toEqual([
    { current_password: "senha inventada", erased_property_ids: ["i1"], erased_authorization_ids: ["a1", "a2"], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [] },
  ]);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("heading", { level: 2 })).toHaveFocus());
});

it("reads again when something else would leave, and sends it only after another click", async () => {
  const dialog = await sheet();
  const confirmed = answer;
  answer = () => {
    properties = [house, { ...house, id: "i2", code: "IM-0002" }];
    answer = confirmed;
    return refuse(409, "conflict");
  };
  await send();
  expect(await dialog.findByText("IM-0002, Casa")).toBeInTheDocument();
  await waitFor(() => expect(dialog.getByText(/^O que será apagado mudou/).closest("[tabindex='-1']")).toHaveFocus());
  expect(dialog.getByLabelText("Senha atual")).toHaveValue("");
  expect(sent).toHaveLength(1);
  await send();
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(sent[1].erased_property_ids).toEqual(["i1", "i2"]);
});

it("says so when the page reads another list by itself", async () => {
  const dialog = await sheet();
  await dialog.findByText("IM-0001, Casa");
  await userEvent.type(dialog.getByLabelText("Senha atual"), "senha inventada");
  properties = [{ ...house, id: "i2", code: "IM-0002" }];
  act(() => void window.dispatchEvent(new Event("visibilitychange")));
  expect(await dialog.findByText("IM-0002, Casa")).toBeInTheDocument();
  expect(dialog.getByText("O que será apagado mudou. Confira a lista e confirme de novo.")).toBeInTheDocument();
  expect(dialog.getByLabelText("Senha atual")).toHaveValue("");
  await press("Confirmar e apagar");
  expect(await dialog.findByText("Preencha este campo.")).toBeInTheDocument();
  expect(sent).toEqual([]);
});

it("keeps the list on the screen when the new one does not load", async () => {
  const dialog = await sheet();
  answer = () => {
    read = () => refuse(422, "x");
    return refuse(409, "conflict");
  };
  await send();
  expect(await dialog.findByText(/Não foi possível carregar a lista nova/)).toBeInTheDocument();
  expect(dialog.getByText("IM-0001, Casa")).toBeInTheDocument();
});

it("keeps sending, without the password, when the person leaves the page and comes back", async () => {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.use(http.post("*/api/contacts/bia/erasure-items", () => held.then(() => answer())));
  const page = (mode: "visible" | "hidden") => (
    <NuqsTestingAdapter hasMemory>
      <Activity mode={mode}>
        <ErasuresPage />
      </Activity>
      <Toaster />
    </NuqsTestingAdapter>
  );
  const { rerender } = renderSignedIn(page("visible"), ["customer:read", "customer:manage"], "agency");
  await press("Conferir");
  await send();
  expect(await screen.findByRole("button", { name: "Enviando…" })).toBeInTheDocument();
  rerender(page("hidden"));
  rerender(page("visible"));
  expect(await screen.findByRole("button", { name: "Enviando…" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Confirmar e apagar" })).not.toBeInTheDocument();
  expect(screen.getByLabelText("Senha atual")).toHaveValue("");
  release();
  expect(await screen.findByText("Confirmado. Os dados são apagados em seguida.")).toBeInTheDocument();
});

it("puts a wrong password on its field", async () => {
  const dialog = await sheet();
  answer = () => refuse(422, "invalid", "Senha incorreta.", "current_password");
  await send();
  expect(await dialog.findByText("Senha incorreta.")).toBeInTheDocument();
  await waitFor(() => expect(dialog.getByLabelText("Senha atual")).toHaveFocus());
});

it.each([
  [403, "forbidden", "Você não pode mais responder a este pedido."],
  [404, "not_found", "Não encontramos este cliente."],
  [409, "refused", "Não há pedido aberto."],
])("takes the form away when it is refused, %i", async (status, code, text) => {
  const dialog = await sheet();
  answer = () => refuse(status, code, "Não há pedido aberto.");
  await send();
  expect(await dialog.findByText(text)).toBeInTheDocument();
  expect(dialog.queryByLabelText("Senha atual")).not.toBeInTheDocument();
  expect(dialog.getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
});

it("promises no erasure while a closed deal still waits for an answer", async () => {
  rows = [{ ...waiting, waits_for_answer: true }];
  const dialog = await sheet();
  expect(await dialog.findByText(/Falta também responder sobre o negócio fechado/)).toBeInTheDocument();
  await send("Confirmar");
  expect(await screen.findByText("Confirmado. Nada foi apagado ainda.")).toBeInTheDocument();
});
