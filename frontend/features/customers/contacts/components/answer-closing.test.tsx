import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { ErasuresPage } from "./erasures-page";
import { list, refuse } from "./test-support";

type Closing = ErasureRequest["closings"][number];

const closing = (id: string, over: Partial<Closing> = {}): Closing => ({
  closing_id: id,
  deal_id: `negocio-${id}`,
  property_title: `Casa ${id}`,
  closed_on: "2026-12-30",
  closed_by_id: "caio",
  recorded_at: "2026-12-30T17:10:00Z",
  is_confirmed: false,
  keeps_until: "2031-12-30",
  ...over,
});
const waiting: ErasureRequest = {
  id: "1",
  status: "open",
  contact_id: "bia",
  contact_name: "Bia Inventada",
  is_contact_removed: false,
  is_only_agency_copy: false,
  broker_id: "caio",
  requested_by_id: "ana",
  created_at: "2026-12-29T15:00:00Z",
  contest_until: "2027-01-03",
  can_contest: false,
  can_attach: false,
  attach_needs_password: false,
  can_cancel: false,
  can_open_document: false,
  can_answer_closing: true,
  closings: [closing("a")],
  is_late: false,
  nobody_can_answer: false,
  waits_for_answer: true,
  waits_for_property_copy: false,
  waiting_since: "2026-12-30T17:10:00Z",
};
const over = { contest_until: "2026-12-31", attach_needs_password: true };

let rows: ErasureRequest[];
let reads: number;
let sent: unknown[];
let answer: () => Response;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-02T12:00:00-03:00") });
  rows = [waiting];
  reads = 0;
  sent = [];
  answer = () => new HttpResponse(null, { status: 204 });
  serveMembers([{ ...member("ana", "Ana Exemplo", true), role: "owner" }, member("caio", "Caio Teste")]);
  server.use(
    http.get("*/api/ownership-requests", () => list([], 0)),
    http.get("*/api/owner-notices", () => list([], 0)),
    http.get("*/api/erasure-requests", ({ request }) => {
      if (new URL(request.url).searchParams.has("answerable")) return list([], 1);
      reads++;
      return list(rows);
    }),
    http.post("*/api/erasure-requests/1/closing-answer", async ({ request }) => {
      sent.push(await request.json());
      return answer();
    }),
  );
});
afterEach(() => vi.useRealTimers());

const open = (permissions = ["customer:read"], hasProperties = false) =>
  renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <ErasuresPage />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    "agency",
    hasProperties,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
async function sheet(button = "Responder") {
  await press(button);
  const dialog = await screen.findByRole("dialog", { name: "Responder sobre o negócio fechado" });
  await waitFor(() => expect(reads).toBeGreaterThan(1));
  return within(dialog);
}
const send = (name = "Responder") => press(name);

it("asks, says since when, and never that the data goes away soon", async () => {
  rows = [{ ...waiting, ...over, is_late: true, closings: [closing("a"), closing("b")] }];
  open();
  expect(await screen.findByRole("heading", { level: 3 })).toHaveAccessibleName(
    "Este pedido espera a sua resposta, Atrasado",
  );
  const item = screen.getByRole("listitem");
  expect(item).toHaveTextContent("2 negócios foram fechados com o cliente depois do pedido.");
  expect(item).toHaveTextContent("Enquanto ninguém responder, nada é apagado. Espera desde 30/12/2026, há 3 dias.");
  expect(item).not.toHaveTextContent("em breve");
});

it.each([
  ["one deal", ["a"], "Um negócio foi fechado depois do pedido, e o cliente participou dele ou era proprietário do imóvel."],
  ["two deals", ["a", "b"], "2 negócios foram fechados depois do pedido, e o cliente participou deles ou era proprietário dos imóveis."],
])("says that the customer may be only the owner of the property, with %s", async (_, ids, text) => {
  rows = [{ ...waiting, ...over, closings: ids.map((id) => closing(id)) }];
  open(["customer:read", "property:read"], true);
  expect(await screen.findByText((content) => content.startsWith(text))).toHaveTextContent(
    "A conta guarda os dados por causa disso?",
  );
});

it.each<[string, Partial<ErasureRequest>, string[], string]>([
  ["the broker", { can_answer_closing: false, can_contest: true, closings: [] }, [], "O pedido espera uma decisão da conta. Até lá, nada é apagado. O seu prazo para contestar não muda."],
  ["an account where nobody can answer", { can_answer_closing: false, nobody_can_answer: true }, ["member:write"], "Ninguém pode responder a este pedido. Convide outro administrador. Enquanto isso, nada é apagado."],
])("tells %s what the request waits for", async (_, change, permissions, text) => {
  rows = [{ ...waiting, ...change }];
  open(["customer:read", ...permissions]);
  await waitFor(() => expect(screen.getByRole("listitem")).toHaveTextContent(text));
  expect(screen.queryByRole("button", { name: "Responder" })).not.toBeInTheDocument();
  expect(screen.queryAllByRole("link", { name: "Ir para Membros" })).toHaveLength(permissions.length);
});

it("keeps the data with a yes, for the closings shown, and lands on the request", async () => {
  rows = [{ ...waiting, closings: [closing("a", { closed_on: "2026-12-01" }), closing("b", { is_confirmed: true, keeps_until: "2031-11-20" })] }];
  open();
  const form = await sheet();
  expect(await form.findByText("A data digitada é anterior ao pedido, mas o registro foi feito depois.")).toBeInTheDocument();
  expect(form.getByText(/Registrado aqui por/)).toHaveTextContent("Registrado aqui por Caio Teste em 30/12/2026 14:10");
  expect(form.getByText("até 20/11/2031")).toBeInTheDocument();
  await send();
  expect(await form.findByText("Escolha Sim ou Não.")).toBeInTheDocument();
  expect(sent).toEqual([]);
  await userEvent.click(form.getByRole("radio", { name: /^Sim, guardar até 30\/12\/2031/ }));
  expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
  await send();
  expect(await screen.findByText("Resposta registrada. Os dados ficam guardados.")).toBeInTheDocument();
  expect(sent).toEqual([{ keeps_data: true, closing_ids: ["a"] }]);
  await waitFor(() => expect(screen.getByRole("heading", { level: 2 })).toHaveFocus());
});

it.each<[string, Partial<ErasureRequest>]>([
  ["the term still ran", {}],
  ["the broker had contested", { contested_at: "2027-01-01T15:00:00Z", attach_until: "2027-01-13" }],
])("says that a no erases the copy of the agency at once, although %s when the customer left", async (_, change) => {
  rows = [{ ...waiting, is_only_agency_copy: true, ...change }];
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Não, seguir com o pedido/ }));
  expect(within(form.getByRole("status")).getByText("A cópia que ficou na imobiliária é apagada em seguida. Não dá para desfazer.")).toBeInTheDocument();
  expect(form.queryByText(/Nada é apagado antes|nada é apagado\./)).not.toBeInTheDocument();
  expect(form.getByRole("button", { name: "Responder e apagar" })).toBeInTheDocument();
});

it.each<[string, Partial<ErasureRequest>, RegExp]>([
  ["the term still runs", {}, /Nada é apagado antes de 03\/01\/2027/],
  ["another deal already keeps the data", { ...over, kept_anyway_until: "2031-12-30", closings: [closing("a"), closing("b", { is_confirmed: true })] }, /continuam guardados até 30\/12\/2031, por causa do negócio já confirmado: Casa b\./],
  ["a deal closed before the request keeps the data", { ...over, kept_anyway_until: "2030-05-10" }, /continuam guardados até 10\/05\/2030, por causa de um negócio que foi fechado antes do pedido\./],
  ["the earlier deal keeps the data longer than the confirmed one", { ...over, kept_anyway_until: "2032-01-15", closings: [closing("a"), closing("b", { is_confirmed: true })] }, /continuam guardados até 15\/01\/2032, por causa de um negócio que foi fechado antes do pedido\./],
  ["a rental lasts", { ...over, kept_by: "rental_in_force" }, /Uma locação em vigor guarda estes dados\. Nada é apagado enquanto ela durar\./],
  ["a rental that ended keeps the data", { ...over, kept_by: "ended_rental", kept_anyway_until: "2031-12-30" }, /continuam guardados até 30\/12\/2031, por causa de uma locação encerrada\./],
  ["it was contested", { ...over, contested_at: "2026-12-30T15:00:00Z", attach_until: "2027-01-09" }, /Caio Teste contestou\. Sem o pedido escrito da pessoa até 09\/01\/2027/],
])("says what a no does when %s, without calling it an erasure", async (_, change, text) => {
  rows = [{ ...waiting, ...change }];
  open();
  const form = await sheet();
  await waitFor(() => expect(form.getByRole("radio", { name: /^Não/ })).toHaveAccessibleDescription(text));
  await userEvent.click(form.getByRole("radio", { name: /^Não/ }));
  expect(form.getByRole("button", { name: "Responder" })).toBeInTheDocument();
});

it("warns that a no erases soon after, and asks for the password", async () => {
  rows = [{ ...waiting, ...over }];
  answer = () => refuse(422, "Senha incorreta.", "current_password");
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Não/ }));
  expect(form.getByRole("button", { name: "Responder e apagar" })).toHaveAccessibleDescription(
    "Os dados são apagados em seguida. Não dá para desfazer.",
  );
  await userEvent.type(form.getByLabelText("Senha atual"), "senha-errada");
  await send("Responder e apagar");
  expect(await form.findByText("Senha incorreta.")).toBeInTheDocument();
  expect(form.getByLabelText("Senha atual")).toHaveValue("");
  expect(form.getByRole("radio", { name: /^Não/ })).toBeChecked();
  answer = () => new HttpResponse(null, { status: 204 });
  await userEvent.type(form.getByLabelText("Senha atual"), "senha-certa");
  await send("Responder e apagar");
  expect(await screen.findByText("Resposta registrada.")).toBeInTheDocument();
  expect(sent.at(-1)).toEqual({ keeps_data: false, closing_ids: ["a"], current_password: "senha-certa" });
});

it("keeps the answer and asks for the password again when the terms changed", async () => {
  rows = [{ ...waiting, ...over }];
  answer = () =>
    HttpResponse.json({ error: { code: "terms_outdated", message: "Erro", field: null } }, { status: 403 });
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Não/ }));
  await userEvent.type(form.getByLabelText("Senha atual"), "senha-inventada");
  await send("Responder e apagar");
  expect((await form.findByText("Nada foi salvo.")).closest("[data-terms-refusal]")).toHaveFocus();
  expect(form.getByText("Digite a senha de novo.")).toBeInTheDocument();
  expect(form.getByLabelText("Senha atual")).toHaveValue("");
  expect(form.getByRole("radio", { name: /^Não/ })).toBeChecked();
});

it("waits for the network to say which deals were closed", async () => {
  open();
  const button = await screen.findByRole("button", { name: "Responder" });
  rows = [{ ...waiting, closings: [closing("a"), closing("b")] }];
  onTestFinished(() => act(() => onlineManager.setOnline(true)));
  act(() => onlineManager.setOnline(false));
  await userEvent.click(button);
  const form = within(await screen.findByRole("dialog", { name: "Responder sobre o negócio fechado" }));
  await act(() => new Promise((done) => setTimeout(done, 50)));
  expect(form.queryByRole("radio")).not.toBeInTheDocument();
  act(() => onlineManager.setOnline(true));
  expect(await form.findByText(/Casa b/)).toBeInTheDocument();
});

it("asks again when another deal was closed meanwhile, with nothing chosen", async () => {
  answer = () => {
    rows = [{ ...waiting, closings: [closing("a"), closing("b")] }];
    return refuse(409, "Os negócios mudaram.", null, "conflict");
  };
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Sim/ }));
  await send();
  const alert = await form.findByText("Os negócios deste pedido mudaram.");
  await waitFor(() => expect(form.getAllByText("Novo")).toHaveLength(1));
  expect(alert.closest("[tabindex]")).toHaveFocus();
  expect(form.getByText("Novo").closest("li")).toHaveTextContent("Casa b");
  for (const radio of form.getAllByRole("radio")) expect(radio).not.toBeChecked();
  answer = () => new HttpResponse(null, { status: 204 });
  await userEvent.click(form.getByRole("radio", { name: /^Sim/ }));
  expect(alert).toBeInTheDocument();
  expect(form.getByText("Novo")).toBeInTheDocument();
  await send();
  await waitFor(() => expect(sent.at(-1)).toEqual({ keeps_data: true, closing_ids: ["a", "b"] }));
});

it("never says that nothing was answered next to an answer that was lost", async () => {
  answer = () => {
    rows = [{ ...waiting, closings: [closing("a"), closing("b")] }];
    return refuse(409, "Os negócios mudaram.", null, "conflict");
  };
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Sim/ }));
  await send();
  await waitFor(() => expect(form.getByText("Novo")).toBeInTheDocument());
  expect(form.getAllByText("Os negócios deste pedido mudaram.")).toHaveLength(1);
  answer = () => HttpResponse.error();
  await userEvent.click(form.getByRole("radio", { name: /^Sim/ }));
  await send();
  expect(await form.findByText(/^Não deu para confirmar se a resposta foi registrada/)).toBeInTheDocument();
  expect(form.queryByText("Os negócios deste pedido mudaram.")).not.toBeInTheDocument();
});

it("says when there is nothing left to answer", async () => {
  open();
  await screen.findByRole("button", { name: "Responder" });
  rows = [{ ...waiting, can_answer_closing: false, waits_for_answer: false, closings: [] }];
  const form = await sheet();
  expect(await form.findByText(/Não há mais nada para responder/)).toBeInTheDocument();
  expect(form.queryByRole("radio")).not.toBeInTheDocument();
  await press("Entendi");
  expect(sent).toEqual([]);
});

it.each([
  [409, "refused", "Este pedido já terminou.", "Este pedido já terminou."],
  [403, "forbidden", "Sem permissão.", "Você não pode mais responder a este pedido."],
])("leaves only Fechar after a %i", async (status, code, message, shown) => {
  answer = () => refuse(status, message, null, code);
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Sim/ }));
  await send();
  expect(await form.findByText(shown)).toBeInTheDocument();
  expect(form.queryByRole("button", { name: "Responder" })).not.toBeInTheDocument();
  expect(form.getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
});

it("does not say that it failed when the answer was lost", async () => {
  answer = () => HttpResponse.error();
  open();
  const form = await sheet();
  await userEvent.click(await form.findByRole("radio", { name: /^Sim/ }));
  await send();
  expect(await form.findByText(/^Não deu para confirmar se a resposta foi registrada/)).toBeInTheDocument();
});

it("changes a no into a yes without a password", async () => {
  rows = [{ ...waiting, waits_for_answer: false, refused_at: "2027-01-01T15:00:00Z", refused_by_id: "ana" }];
  open();
  await waitFor(() => expect(screen.getByRole("listitem")).toHaveTextContent("Ana Exemplo (você) respondeu Não em 01/01/2027."));
  const form = await sheet("Mudar para Sim");
  await form.findByRole("button", { name: "Guardar os dados" });
  expect(form.queryByRole("radio")).not.toBeInTheDocument();
  await send("Guardar os dados");
  await waitFor(() => expect(sent).toEqual([{ keeps_data: true, closing_ids: ["a"] }]));
});
