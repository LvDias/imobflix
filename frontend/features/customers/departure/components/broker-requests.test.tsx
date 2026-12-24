import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { BrokerRequest } from "../api/use-record";
import { MemberDeparturesPage } from "./member-departures-page";

const waiting: BrokerRequest = {
  id: "pedido",
  departure_id: "saida",
  broker_name: "Caio Teste",
  left_on: "2026-12-20",
  contact_id: "bia",
  customer_name: "Bia I.",
  place: "left",
  kind: "erasure",
  note: null,
  recorded_on: "2026-12-21",
  is_late: false,
};

let rows: BrokerRequest[];
let sent: { id: unknown; body: unknown }[];
let respond: () => Response | Promise<Response>;
let reads: number;
let erasures: { block?: string }[];

beforeEach(() => {
  rows = [waiting];
  sent = [];
  reads = 0;
  erasures = [];
  respond = () => {
    rows = rows.slice(1);
    return new HttpResponse(null, { status: 204 });
  };
  server.use(
    http.get("*/api/member-departures", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("*/api/erasure-requests", ({ request }) => {
      const isAsked = request.url.includes("contact_id=bia") && request.url.includes("status=open");
      return HttpResponse.json({ data: isAsked ? erasures : [], meta: { page: 1, per_page: 20, total: erasures.length } });
    }),
    http.get("*/api/broker-requests", () => {
      reads++;
      return HttpResponse.json({ data: rows });
    }),
    http.post("*/api/broker-requests/:id/answer", async ({ request, params }) => {
      sent.push({ id: params.id, body: await request.json() });
      return respond();
    }),
  );
});

const open = (permissions = ["customer:read", "customer:manage"], kind: "agency" | "individual" = "agency") =>
  renderSignedIn(<><MemberDeparturesPage /><Toaster /></>, permissions, kind);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));
const refused = (message: string) =>
  HttpResponse.json({ error: { code: "refused", field: null, message } }, { status: 409 });

describe("what who left recorded for a customer", () => {
  it.each<[string, string[], "agency" | "individual"]>([
    ["who does not manage customers", ["customer:read"], "agency"],
    ["the individual account", ["customer:read", "customer:manage"], "individual"],
  ])("is not read for %s", async (_, permissions, kind) => {
    const { client } = open(permissions, kind);
    await screen.findByRole("heading", { level: 1 });
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toBe(0);
  });

  it("says where each customer is, what is late, and offers only what the agency can do", async () => {
    rows = [
      { ...waiting, is_late: true },
      { ...waiting, id: "2", place: "held" },
      { ...waiting, id: "3", place: "removed" },
      { ...waiting, id: "4", kind: "correction", note: "O endereço." },
    ];
    open();
    const region = within(await screen.findByRole("region", { name: "Pedidos de clientes" }));
    const items = region.getAllByRole("listitem");
    expect(within(items[0]!).getByRole("heading")).toHaveAccessibleName("Pedido para apagar os dados de Bia I., Atrasado");
    expect(items[0]).toHaveTextContent("Registrado por Caio Teste em 21/12/2026. Saiu da imobiliária em 20/12/2026.");
    expect(items[1]).not.toHaveTextContent("Atrasado");
    expect(within(items[1]!).getByRole("link", { name: "Abrir cadastro" })).toHaveAttribute("href", "/clientes/bia");
    expect(await within(items[2]!).findByRole("link")).toHaveAttribute("href", "/clientes/removidos");
    expect(items[3]).toHaveTextContent("O que corrigir: O endereço.");
    const names = (item: HTMLElement) => within(item).getAllByRole("button").map(({ textContent }) => textContent);
    expect(items.map(names)).toEqual([["Apagar dados", "Recusar"], ["Apagar dados", "Recusar"], ["Recusar"], ["Já resolvi"]]);
  });

  it.each([
    ["left", "A cópia que ficou na imobiliária é apagada, menos o que um negócio fechado exige. Os dados que foram com Caio Teste não mudam. Não dá para desfazer."],
    ["held", "Todos os dados do cliente são apagados, menos o que um negócio fechado exige, e não vão para Caio Teste no fim da retenção. Não há prazo para contestar. Até o pedido ser aplicado, dá para cancelar em Pedidos para apagar dados. Depois, não dá para desfazer."],
  ] as const)("erases with the password, says what goes (%s) and lands on the page after the last one", async (place, effect) => {
    rows = [{ ...waiting, place }];
    open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(form.getByText(/^(Não|Depois, não) dá para desfazer\.$/).parentElement).toHaveTextContent(effect);
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(sent).toEqual([]);
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([{ id: "pedido", body: { answer: "done", current_password: "certa" } }]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
    expect(screen.queryByText("Pedidos de clientes")).not.toBeInTheDocument();
  });

  it("refuses with a reason and lands on the section while there are others", async () => {
    rows = [waiting, { ...waiting, id: "2", customer_name: "Davi T.", kind: "correction", note: "O nome." }];
    open();
    await press("Recusar: pedido de Bia I.");
    const form = await sheet("Recusar o pedido de Bia I.?");
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    expect(await form.findByText("Escreva o motivo.")).toBeInTheDocument();
    await userEvent.type(form.getByLabelText("Motivo"), "Não é a mesma pessoa.");
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Pedidos de clientes" })).toHaveFocus());
    expect(sent).toEqual([{ id: "pedido", body: { answer: "refused", reason: "Não é a mesma pessoa." } }]);
    await press("Já resolvi: pedido de Davi T.");
    await userEvent.click((await sheet("Marcar como resolvido?")).getByRole("button", { name: "Já resolvi" }));
    await waitFor(() => expect(sent.at(-1)).toEqual({ id: "2", body: { answer: "done" } }));
  });

  it("empties a wrong password, and says why it was refused also after the request left the list", async () => {
    open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () =>
      HttpResponse.json({ error: { code: "validation", field: "current_password", message: "Senha incorreta." } }, { status: 422 });
    await userEvent.type(form.getByLabelText("Senha atual"), "errada");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    respond = () => {
      rows = [];
      return refused("Este pedido já foi respondido.");
    };
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText("Este pedido não está mais aberto.")).toBeInTheDocument();
    expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    expect(form.queryByRole("button", { name: "Apagar dados" })).not.toBeInTheDocument();
    expect(form.getByText("Este pedido já foi respondido.").closest("[tabindex='-1']")).toHaveFocus();
    // The other one is the X of the sheet.
    await userEvent.click(form.getAllByRole("button", { name: "Fechar" })[0]!);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("offers only to close when somebody else answered with the sheet open", async () => {
    const { client } = open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    rows = [];
    await client.invalidateQueries({ queryKey: ["customers"] });
    const over = await form.findByText("Este pedido não está mais aberto.");
    expect(over.closest("[tabindex='-1']")).toHaveFocus();
    expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    expect(form.getAllByRole("button").map(({ textContent }) => textContent)).toEqual(["Fechar", "Fechar"]);
  });

  it.each([
    ["the whole customer", {}, "/clientes/apagamentos"],
    ["only one item", { block: "address" }, "/clientes/removidos"],
  ])("sends a removed customer with an open request for %s to where it can be handled", async (_, erasure, href) => {
    rows = [{ ...waiting, place: "removed" }];
    erasures = [erasure];
    open();
    const item = within(await screen.findByRole("region", { name: "Pedidos de clientes" })).getByRole("listitem");
    expect(await within(item).findByRole("link")).toHaveAttribute("href", href);
    const says = "Já existe um pedido aberto para este cliente. Acompanhe em Pedidos para apagar dados.";
    if (href.endsWith("apagamentos")) expect(item).toHaveTextContent(says);
    else expect(item).not.toHaveTextContent(says);
  });

  it("does not lose the focus nor close another sheet when the answer is late", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    respond = async () => {
      await held;
      rows = [];
      return new HttpResponse(null, { status: 204 });
    };
    open();
    await press("Recusar: pedido de Bia I.");
    const form = await sheet("Recusar o pedido de Bia I.?");
    await userEvent.type(form.getByLabelText("Motivo"), "x");
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.getByRole("button", { name: "Recusar: pedido de Bia I." })).toHaveFocus());
    release();
    expect(await screen.findByText("Pedido recusado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });
});
