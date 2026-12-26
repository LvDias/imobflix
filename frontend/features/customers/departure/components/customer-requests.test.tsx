import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { CustomerRequest } from "../api/use-record";
import { MyDeparturePage } from "./my-departure-page";

const waiting: CustomerRequest = {
  id: "pedido",
  kind: "erasure",
  customer_name: "Bia I.",
  note: null,
  recorded_on: "2026-12-21",
  answer_until: "2099-01-02",
  has_arrived: false,
  arrived_contact_id: null,
  answer: null,
  answered_on: null,
  contest_reason: null,
  block: null,
  document_kind: null,
  is_held: false,
  was_removed: false,
  was_applied: false,
  is_attached: false,
  contested_before: false,
  has_own_erasure_request: false,
  waits_for_rental: false,
};
const closed = { customer_name: null, note: null, answer_until: null, answered_on: "2026-12-23" };

let requests: CustomerRequest[];
let properties: { code: string; has_left: boolean }[];
let sent: unknown[];
let respond: () => Response;
const erased = () => HttpResponse.json({ data: { kept_until: null, waits_for_rental: false } } satisfies components["schemas"]["AnsweredCustomerRequestResponse"]);
const refused = (code: string, message: string, status = 409, field: string | null = null) =>
  HttpResponse.json({ error: { code, field, message } }, { status });

beforeEach(() => {
  requests = [waiting];
  properties = [];
  sent = [];
  respond = () => erased();
  const departure = {
    id: "saida",
    agency_name: "Imobiliária Exemplo",
    left_on: "2026-12-20",
    was_removed: false,
    hold_days: 90,
    held_deals: 0,
    commissions_to_answer: 0,
    without_commission: 0,
  };
  server.use(
    http.get("*/api/departures/:id", () => HttpResponse.json({ data: departure, deals: [], properties })),
    http.get("*/api/departures/:id/requests", () => HttpResponse.json({ data: requests })),
    http.post("*/api/departures/:id/requests/:request/answer", async ({ request }) => {
      sent.push(await request.json());
      return respond();
    }),
  );
});

const open = (kind: "individual" | "agency" = "individual") =>
  renderSignedIn(<><MyDeparturePage id="saida" /><Toaster /></>, [], kind);
const section = async () => within(await screen.findByRole("region", { name: "Pedidos de clientes" }));
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

describe("the requests of customers who left", () => {
  it("are not on the page when there is none, and say that one may have a term when they cannot be read", async () => {
    requests = [];
    const none = open();
    expect(await screen.findByText(/Nenhum negócio ficou pendente/)).toBeInTheDocument();
    await waitFor(() => expect(none.client.isFetching()).toBe(0));
    expect(screen.queryByText("Pedidos de clientes")).not.toBeInTheDocument();
    none.unmount();
    server.use(http.get("*/api/departures/:id/requests", () => HttpResponse.json({}, { status: 500 }), { once: true }));
    requests = [waiting];
    open();
    expect(await screen.findByText(/Pode haver um com prazo\./)).toBeInTheDocument();
    await press("Tentar novamente");
    expect(await screen.findByText("Responda até o fim do dia 02/01/2099. Sem resposta, os dados são apagados quando nada mais obrigar a guardá-los.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });

  it("erases what waits with the password, and empties a wrong one", async () => {
    open();
    await press("Apagar dados: os dados de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(form.getByText(/^Os dados deste cliente não vão chegar à sua conta\./)).toHaveTextContent("Não dá para desfazer.");
    respond = () => refused("validation", "Senha incorreta.", 422, "current_password");
    const password = form.getByLabelText("Senha atual");
    await userEvent.type(password, "errada");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(password).toHaveValue("");
    expect(password).toHaveFocus();
    respond = () => {
      requests = [{ ...waiting, ...closed, answer: "done" }];
      return erased();
    };
    await userEvent.type(password, "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await screen.findByText("Você apagou em 23/12/2026.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Pedido para apagar os dados de um cliente" })).toHaveFocus());
    expect(sent.at(-1)).toEqual({ answer: "done", current_password: "certa", saw_arrival: false });
    expect(screen.queryByText(/Bia/)).not.toBeInTheDocument();
  });

  it.each([
    ["the whole customer, with properties that left", {}, true, 1],
    ["the whole customer, without any", {}, false, 0],
    ["one item, with properties that left", { block: "address" as const }, true, 0],
  ])("says what it does to a property that waits: %s", async (_, change, hasLeft, times) => {
    requests = [{ ...waiting, ...change }];
    if (hasLeft) properties = [{ code: "IM-0002", has_left: true }];
    open();
    await press(/^Apagar dados: /);
    const form = within(await screen.findByRole("dialog"));
    expect(form.queryAllByText(/^Se esta pessoa é a única proprietária de um imóvel que ainda não chegou à sua conta/)).toHaveLength(times);
    const button = form.getByRole("button", { name: "Apagar dados" });
    if (times) expect(button).toHaveAccessibleDescription(/Não dá para desfazer\. Se esta pessoa é a única proprietária.* Se houver locação em um destes imóveis, os dados podem ficar guardados por até 5 anos/);
  });

  it("contests what waits without telling the agency", async () => {
    open();
    await press("Contestar: os dados de Bia I.");
    const form = await sheet("Contestar o pedido");
    expect(form.getByText(/A imobiliária não fica sabendo\./)).toBeInTheDocument();
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    expect(await form.findByText("Diga por que você contesta.")).toBeInTheDocument();
    await userEvent.type(form.getByLabelText("Motivo da contestação"), "Ainda atendo.");
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    expect(await screen.findByText("Contestação enviada.")).toBeInTheDocument();
    expect(sent).toEqual([{ answer: "contested", reason: "Ainda atendo.", saw_document: false }]);
  });

  it("shows the written request that arrived meanwhile before a new click, with what was typed", async () => {
    requests = [{ ...waiting, is_held: true }];
    open();
    expect(await screen.findByText(/negócio retido\. A imobiliária vê a sua resposta\./)).toBeInTheDocument();
    await press("Contestar: os dados de Bia I.");
    const form = await sheet("Contestar o pedido");
    expect(form.getByText("Se anexar, os dados são apagados.")).toBeInTheDocument();
    await userEvent.type(form.getByLabelText("Motivo da contestação"), "Ainda atendo.");
    respond = () => {
      requests = [{ ...waiting, is_held: true, is_attached: true }];
      return refused("conflict", "Mudou.");
    };
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    const warning = await form.findByText(/A sua contestação fica registrada, mas não impede/);
    await waitFor(() => expect(warning.closest("[tabindex='-1']")).toHaveFocus());
    expect(form.getByLabelText("Motivo da contestação")).toHaveValue("Ainda atendo.");
    expect(sent).toHaveLength(1);
    respond = () => erased();
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ saw_document: true }));
  });

  it("sends who arrived to the record, and only in the individual account", async () => {
    requests = [{ ...waiting, answer_until: null, has_arrived: true, arrived_contact_id: "bia" }];
    const own = open();
    expect(await screen.findByRole("link", { name: "Abrir cadastro" })).toHaveAttribute("href", "/clientes/bia");
    expect(screen.getByText(/use Anonimizar no cadastro\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /apag/i })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Responda até/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Contestar: os dados de Bia I." })).toBeInTheDocument();
    own.unmount();
    open("agency");
    expect(await screen.findByText("Abra a sua conta individual para ver o cadastro.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Abrir cadastro" })).not.toBeInTheDocument();
  });

  it("only records that one item of who arrived was erased", async () => {
    requests = [{ ...waiting, answer_until: null, has_arrived: true, arrived_contact_id: "bia", block: "address" }];
    open();
    await press("Já apaguei: endereço de Bia I.");
    const form = await sheet("Você já apagou endereço de Bia I.?");
    expect(form.getByText(/nada é apagado por aqui/)).toBeInTheDocument();
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Já apaguei" }));
    expect(await screen.findByText("Resposta enviada.")).toBeInTheDocument();
  });

  it("does not say that the data was erased when the answer does not say it", async () => {
    open();
    await press("Apagar dados: os dados de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () => new HttpResponse(null, { status: 200, headers: { "Content-Length": "0" } });
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await screen.findByText("Resposta enviada.")).toBeInTheDocument();
    expect(screen.queryByText("Dados apagados.")).not.toBeInTheDocument();
  });

  it.each([
    [
      { kept_until: "2031-06-01" },
      "Resposta enviada. Os dados ficam guardados até 01/06/2031.",
      "Por causa de uma locação encerrada, os dados ficam guardados até 01/06/2031 e depois são apagados. Eles não vão para a sua conta.",
    ],
    [
      { waits_for_rental: true },
      "Resposta enviada. Os dados são apagados depois que a locação acabar.",
      "Por causa de uma locação em vigor, os dados só podem ser apagados depois que ela acabar. Eles não vão para a sua conta.",
    ],
  ])("does not say that the data was erased while a rental keeps it: %o", async (kept, toast, text) => {
    open();
    await press("Apagar dados: os dados de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () => {
      requests = [
        { ...waiting, ...closed, ...kept, answer: "done" },
        { ...waiting, ...closed, ...kept, id: "vencido", answer: "expired" },
      ];
      return HttpResponse.json({ data: { kept_until: null, waits_for_rental: false, ...kept } });
    };
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await screen.findByText(toast)).toBeInTheDocument();
    const [done, expired] = (await section()).getAllByRole("listitem");
    await waitFor(() => expect(done).toHaveTextContent(`Você mandou apagar em 23/12/2026.${text}`));
    expect(expired).toHaveTextContent(`Encerrado em 23/12/2026, sem uma resposta sua.${text}`);
    expect(screen.queryByText(/Dados apagados|Você apagou|foram apagados/)).not.toBeInTheDocument();
  });

  it("says what each situation changes", async () => {
    requests = [
      { ...waiting, id: "1", contested_before: true, document_kind: "cpf" },
      { ...waiting, id: "2", was_removed: true },
      { ...waiting, id: "3", is_held: true, was_applied: true },
      { ...waiting, id: "4", answer_until: "2026-01-01" },
      { ...waiting, ...closed, id: "5", answer: "cancelled" },
      { ...waiting, ...closed, id: "6", answer: "expired" },
      { ...waiting, ...closed, id: "7", answer: "contested", contest_reason: "Ainda atendo.", is_held: true, was_applied: true },
      { ...waiting, ...closed, id: "8", answer: "done", is_held: true },
      { ...waiting, id: "9", answer_until: "2026-01-01", is_held: true },
    ];
    open();
    const items = (await section()).getAllByRole("listitem");
    const says = (index: number, text: string) => expect(items[index]).toHaveTextContent(text);
    says(0, "Pedido para apagar um arquivo (CPF) de Bia I.");
    says(0, "A contestação que você fez antes de sair não vale para a sua cópia. Responda de novo.");
    says(1, "Você tinha removido este cliente. Os dados ficaram na imobiliária, que vê a sua resposta.");
    says(2, "A imobiliária já apagou estes dados. Eles não vão mais para a sua conta.");
    says(3, "O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los.");
    says(4, "Encerrado em 23/12/2026. Nada foi apagado por este pedido.");
    says(5, "Encerrado em 23/12/2026, sem uma resposta sua. Os dados foram apagados.");
    says(6, "Você contestou em 23/12/2026.Ainda atendo.A imobiliária já apagou estes dados.");
    says(7, "A imobiliária apaga em seguida, menos os dados que ficam guardados por causa de um negócio fechado.");
    says(8, "O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los.");
    for (const index of [2, 3, 4, 5, 6, 7, 8]) {
      expect(within(items[index] as HTMLElement).queryByRole("button")).not.toBeInTheDocument();
    }
  });

  it("asks before a correction is marked as done, and lands on it", async () => {
    requests = [{ ...waiting, kind: "correction", answer_until: null, note: "O endereço está antigo." }];
    open();
    expect(await screen.findByText("O que corrigir: O endereço está antigo.")).toBeInTheDocument();
    await press("Já resolvi: correção de Bia I.");
    respond = () => {
      requests = [{ ...waiting, ...closed, kind: "correction", answer: "done" }];
      return erased();
    };
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Já resolvi" }));
    expect(await screen.findByText("Você resolveu em 23/12/2026.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Pedido para corrigir dados de um cliente" })).toHaveFocus();
    expect(sent).toEqual([{ answer: "done", saw_arrival: false }]);
  });

  it("reads the page again when the request was already answered, and keeps the sheet with the reason", async () => {
    open();
    await press("Apagar dados: os dados de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () => {
      requests = [{ ...waiting, ...closed, answer: "expired" }];
      return refused("refused", "Este pedido já foi respondido.");
    };
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await screen.findByText("Este pedido já foi respondido.")).toBeInTheDocument();
    expect(await screen.findByText("Este pedido não está mais aberto.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Apagar os dados de Bia I.?" })).toBeInTheDocument();
  });

  it("keeps the sheet of another request open when an answer is late, and does not lose the focus", async () => {
    requests = [waiting, { ...waiting, id: "outro", customer_name: "Davi T." }];
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.post("*/api/departures/:id/requests/pedido/answer", async () => {
        await held;
        requests = [{ ...waiting, id: "outro", customer_name: "Davi T." }, { ...waiting, ...closed, answer: "contested" }];
        return erased();
      }),
    );
    open();
    for (const name of ["Bia I.", "Davi T."]) {
      await press(`Contestar: os dados de ${name}`);
      await userEvent.type((await sheet("Contestar o pedido")).getByLabelText("Motivo da contestação"), name);
      if (name === "Davi T.") break;
      await press("Enviar contestação");
      await press("Cancelar");
      await press("Descartar");
    }
    release();
    expect(await screen.findByText("Contestação enviada.")).toBeInTheDocument();
    expect(screen.getByLabelText("Motivo da contestação")).toHaveValue("Davi T.");
  });

  it.each(["Apagar dados", "Contestar"])("lands on the request when the sheet was closed while sending (%s)", async (action) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.post("*/api/departures/:id/requests/:request/answer", async () => {
        await held;
        requests = [{ ...waiting, ...closed, answer: action === "Contestar" ? "contested" : "done" }];
        return erased();
      }),
    );
    open();
    await press(`${action}: os dados de Bia I.`);
    const form = within(await screen.findByRole("dialog"));
    await userEvent.type(form.getByLabelText(action === "Contestar" ? "Motivo da contestação" : "Senha atual"), "x");
    await userEvent.click(form.getByRole("button", { name: action === "Contestar" ? "Enviar contestação" : "Apagar dados" }));
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.getByRole("button", { name: `${action}: os dados de Bia I.` })).toHaveFocus());
    release();
    await waitFor(() => expect(screen.getByRole("heading", { name: /^Pedido para .* de um cliente$/ })).toHaveFocus());
  });

  it("says why a correction was refused after its button is gone", async () => {
    requests = [{ ...waiting, kind: "correction", answer_until: null, note: "O endereço." }];
    open();
    await press("Já resolvi: correção de Bia I.");
    respond = () => {
      requests = [{ ...waiting, ...closed, kind: "correction", answer: "done" }];
      return refused("refused", "Este pedido já foi respondido.");
    };
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Já resolvi" }));
    const reason = await screen.findByText("Este pedido já foi respondido.");
    expect(screen.getByText("Você resolveu em 23/12/2026.")).toBeInTheDocument();
    await waitFor(() => expect(reason.closest("[tabindex='-1']")).toHaveFocus());
  });

  it("does not say that nothing was recorded when the answer is lost, and reads the request again", async () => {
    open();
    await press("Apagar dados: os dados de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () => {
      requests = [{ ...waiting, ...closed, answer: "done" }];
      return HttpResponse.error();
    };
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText(/^Não deu para confirmar se a resposta foi enviada\./)).toBeInTheDocument();
    expect(await form.findByText("Este pedido não está mais aberto.")).toBeInTheDocument();
  });

  it.each([
    ["one item", { block: "address" as const }, "Já apaguei"],
    ["the whole customer", {}, undefined],
  ])("does not erase who arrived with the sheet open, and asks for a new click (%s)", async (_, item, next) => {
    requests = [{ ...waiting, ...item }];
    open();
    await press(/^Apagar dados: /);
    const form = within(await screen.findByRole("dialog"));
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    respond = () => {
      requests = [{ ...waiting, ...item, answer_until: null, has_arrived: true, arrived_contact_id: "nova" }];
      return next ? refused("conflict", "Conflito") : refused("refused", "Este cliente já está na sua conta.");
    };
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    const warning = await form.findByText(/^Este cliente chegou à sua conta enquanto esta página estava aberta\. Nada foi apagado\./);
    await waitFor(() => expect(warning.closest("[tabindex='-1']")).toHaveFocus());
    expect(form.queryAllByRole("alert")).toHaveLength(1);
    expect(form.queryByRole("button", { name: "Apagar dados" })).not.toBeInTheDocument();
    expect(sent).toEqual([{ answer: "done", current_password: "certa", saw_arrival: false }]);
    if (!next) return expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    respond = () => erased();
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: next }));
    await waitFor(() => expect(sent.at(-1)).toEqual({ answer: "done", current_password: "certa", saw_arrival: true }));
  });

  const ownRequest = /^Você registrou que este cliente pediu para ser apagado\. Se a imobiliária concordar com aquele pedido, os dados dele são apagados mesmo com esta contestação\.$/;

  it.each([
    ["held", { is_held: true }],
    ["removed", { was_removed: true }],
  ])("warns before contesting that a request of their own may still erase who is %s", async (_, where) => {
    requests = [{ ...waiting, ...where, has_own_erasure_request: true }];
    open();
    await press("Contestar: os dados de Bia I.");
    const form = await sheet("Contestar o pedido");
    expect(form.getByText(ownRequest).closest("[role=status]")).toHaveTextContent("Depois da contestação, a imobiliária tem um prazo");
  });

  it("does not warn when the customer already left: the yes of the agency erases only its copy", async () => {
    requests = [{ ...waiting, has_own_erasure_request: true }];
    open();
    await press("Contestar: os dados de Bia I.");
    const form = await sheet("Contestar o pedido");
    expect(form.getByText("Os dados continuam esperando por você. A imobiliária não fica sabendo.")).toBeInTheDocument();
    expect(form.queryByText(ownRequest)).not.toBeInTheDocument();
  });
});
