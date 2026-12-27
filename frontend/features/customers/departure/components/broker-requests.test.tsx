import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { DeparturesBlock } from "@/features/customers/agenda/components/home-blocks";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { BrokerRequest } from "../api/use-record";
import { MemberDeparturesPage } from "./member-departures-page";

type Schemas = components["schemas"];
const noItems: Schemas["ErasureItemsDto"] = { properties: [], erased_property_authorizations: [], erased_rental_files: [], leaving_units: [], kept_property_authorizations: [], kept_property_files: [], kept_property_photos: [] };
const owned = (id: string, code: string) => ({ id, code, title: "Casa", is_removed: false, has_left: false, has_other_owners: false });
const noIds = { erased_property_ids: [], erased_authorization_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [] };

const waiting: BrokerRequest = {
  id: "pedido",
  departure_id: "saida",
  broker_name: "Caio Teste",
  left_on: "2026-12-20",
  contact_id: "bia",
  customer_name: "Bia I.",
  place: "left",
  is_copy_erased: false,
  kind: "erasure",
  note: null,
  recorded_on: "2026-12-21",
  is_late: false,
  waits_for_property_copy: false,
};

let rows: BrokerRequest[];
let sent: { id: unknown; body: unknown }[];
let items: Schemas["ErasureItemsDto"];
let readsItems: () => Response | undefined;
let respond: () => Response | Promise<Response>;
let reads: number;
let erasures: { block?: string }[];
let readsErasures: () => Response | undefined;

beforeEach(() => {
  rows = [waiting];
  sent = [];
  reads = 0;
  erasures = [];
  readsErasures = () => undefined;
  items = noItems;
  readsItems = () => undefined;
  respond = () => {
    rows = rows.slice(1);
    return new HttpResponse(null, { status: 204 });
  };
  server.use(
    http.get("*/api/member-departures", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("*/api/erasure-requests", ({ request }) => {
      const failed = readsErasures();
      if (failed) return failed;
      const isAsked = request.url.includes("contact_id=bia") && request.url.includes("status=open");
      return HttpResponse.json({ data: isAsked ? erasures : [], meta: { page: 1, per_page: 20, total: erasures.length } });
    }),
    http.get("*/api/contacts/bia/erasure-items", () => readsItems() ?? HttpResponse.json({ data: items })),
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

const open = (permissions = ["customer:read", "customer:manage"], kind: "agency" | "individual" = "agency", hasProperties = false) =>
  renderSignedIn(<><MemberDeparturesPage /><Toaster /></>, permissions, kind, hasProperties);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));
const refused = (message: string) =>
  HttpResponse.json({ error: { code: "refused", field: null, message } }, { status: 409 });

describe("what who left recorded for a customer", () => {
  it.each<[string, string[], "agency" | "individual"]>([
    ["who does not manage customers", ["customer:read"], "agency"],
    ["the individual account", ["customer:read", "customer:manage"], "individual"],
  ])("is not read for %s", async (_, permissions, kind) => {
    rows = [{ ...waiting, is_copy_erased: true }];
    const { client } = open(permissions, kind);
    await screen.findByRole("heading", { level: 1 });
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toBe(0);
    expect(screen.queryByText(/já foi apagado, porque o prazo acabou/)).not.toBeInTheDocument();
  });

  const erased = "O cadastro deste cliente já foi apagado, porque o prazo acabou. Se você concordar, a pessoa sai também dos imóveis e das autorizações.";

  it("says what a yes still does after the term erased the copy, without a link to the record", async () => {
    rows = [{ ...waiting, is_copy_erased: true }];
    open();
    const item = within(await screen.findByRole("region", { name: "Pedidos de clientes" })).getByRole("listitem");
    expect(item).toHaveTextContent(erased);
    expect(item).not.toHaveTextContent("Aqui ficou só uma cópia");
    expect(within(item).queryByRole("link")).not.toBeInTheDocument();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    const send = await form.findByRole("button", { name: "Apagar dados" });
    expect(send).toHaveAccessibleDescription(
      `${erased} O imóvel que é só dela perde os dados, as fotos e os arquivos, e a autorização que só ela deu é apagada. Se um negócio fechado ainda guarda os dados, isso acontece no fim do prazo dele. Os dados que foram com Caio Teste não mudam. Não dá para desfazer.`,
    );
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(send);
    await waitFor(() =>
      expect(sent).toEqual([{ id: "pedido", body: { answer: "done", current_password: "certa", saw_held: false, ...noIds } }]),
    );
  });

  it("says in the no that the person stays in the properties after the term erased the copy", async () => {
    rows = [{ ...waiting, is_copy_erased: true }];
    open();
    await press("Recusar: pedido de Bia I.");
    expect((await sheet("Recusar o pedido de Bia I.?")).getByRole("button", { name: "Recusar pedido" })).toHaveAccessibleDescription(
      "Nada é apagado por este pedido, e a pessoa continua nos imóveis e nas autorizações. Não dá para desfazer.",
    );
  });

  const properties =
    "O cliente sai também dos imóveis e das autorizações. O imóvel que é só dele perde os dados, as fotos e os arquivos, e a autorização que só ele deu é apagada.";

  it.each([
    ["left", `A cópia que ficou na imobiliária é apagada, menos os dados que ficam guardados por causa de um negócio fechado. ${properties} Os dados que foram com Caio Teste não mudam. Não dá para desfazer.`],
    ["held", `Todos os dados do cliente são apagados, menos os dados que ficam guardados por causa de um negócio fechado, e não vão para Caio Teste no fim da retenção. ${properties} Não há prazo para contestar. Até o pedido ser aplicado, dá para cancelar em Pedidos para apagar dados. Depois, não dá para desfazer.`],
  ] as const)("says what a yes does to the properties only where the account has them (%s)", async (place, effect) => {
    rows = [{ ...waiting, place }];
    open(undefined, undefined, true);
    await press("Apagar dados: pedido de Bia I.");
    const send = await (await sheet("Apagar os dados de Bia I.?")).findByRole("button", { name: "Apagar dados" });
    expect(send).toHaveAccessibleDescription(effect);
  });

  it("speaks of the copy while a server older than the page does not say that it was erased", async () => {
    rows = [{ ...waiting, is_copy_erased: undefined as never }];
    open();
    expect(await screen.findByText("Este cliente saiu com o corretor. Aqui ficou só uma cópia.")).toBeInTheDocument();
    expect(screen.queryByText(erased)).not.toBeInTheDocument();
  });

  it("says before and after a yes that it waits for the copy of a property, and promises no day", async () => {
    rows = [{ ...waiting, waits_for_property_copy: true }];
    open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(await form.findByRole("button", { name: "Apagar dados" })).toHaveAccessibleDescription(
      /Se você concordar, os dados não são apagados na hora: antes, um imóvel que saiu com um corretor precisa ser copiado para ele\. Pode demorar se o imóvel tiver uma locação em vigor\./,
    );
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(
      await screen.findByText("Pedido aceito. Os dados são apagados depois que a cópia for feita."),
    ).toBeInTheDocument();
    expect(screen.queryByText("Pedido para apagar aceito.")).not.toBeInTheDocument();
  });

  it("asks for a new click when the term erased the copy with the sheet open", async () => {
    const { client } = open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    rows = [{ ...waiting, is_copy_erased: true }];
    await client.invalidateQueries({ queryKey: ["customers"] });
    const notice = await form.findByText(/^O prazo acabou enquanto esta página estava aberta: o cadastro deste cliente foi apagado/);
    expect(notice.closest("[tabindex='-1']")).toHaveFocus();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    expect(sent).toEqual([]);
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
    ["left", "A cópia que ficou na imobiliária é apagada, menos os dados que ficam guardados por causa de um negócio fechado. Os dados que foram com Caio Teste não mudam. Não dá para desfazer."],
    ["held", "Todos os dados do cliente são apagados, menos os dados que ficam guardados por causa de um negócio fechado, e não vão para Caio Teste no fim da retenção. Não há prazo para contestar. Até o pedido ser aplicado, dá para cancelar em Pedidos para apagar dados. Depois, não dá para desfazer."],
  ] as const)("erases with the password, says what goes (%s) and lands on the page after the last one", async (place, effect) => {
    rows = [{ ...waiting, place }];
    open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect((await form.findByText(/^(Não|Depois, não) dá para desfazer\.$/)).parentElement).toHaveTextContent(effect);
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(sent).toEqual([]);
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([{ id: "pedido", body: { answer: "done", current_password: "certa", saw_held: place === "held", ...noIds } }]);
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
    await userEvent.type(await form.findByLabelText("Senha atual"), "errada");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    respond = () => {
      rows = [];
      return refused("Este pedido já foi respondido.");
    };
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText("Este pedido não está mais aberto.")).toBeInTheDocument();
    expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    expect(form.queryByRole("button", { name: "Apagar dados" })).not.toBeInTheDocument();
    expect(form.getByText("Este pedido já foi respondido.").closest("[tabindex='-1']")).toHaveFocus();
    // The other one is the X of the sheet.
    await userEvent.click(form.getAllByRole("button", { name: "Fechar" })[0]!);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("sends a removed customer to Clientes removidos when the open requests cannot be read", async () => {
    rows = [{ ...waiting, place: "removed" }];
    erasures = [{}];
    readsErasures = () => new HttpResponse(null, { status: 500 });
    open();
    expect(await screen.findByRole("link", { name: "Abrir Clientes removidos" })).toBeInTheDocument();
    expect(screen.getByText("Para atender, apague em Clientes removidos. Este pedido se encerra sozinho.")).toBeInTheDocument();
  });

  const moved = "A situação deste cliente mudou enquanto esta página estava aberta, e nada foi apagado. Leia de novo o que será apagado.";
  const onlyCopy = /A cópia que ficou na imobiliária é apagada/;

  it("asks for a new click when the hold ended before the yes", async () => {
    rows = [{ ...waiting, place: "held" }];
    open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    respond = () => {
      rows = [waiting];
      return HttpResponse.json({ error: { code: "conflict", field: null, message: "" } }, { status: 409 });
    };
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect((await form.findByText(moved)).closest("[tabindex='-1']")).toHaveFocus();
    expect(form.getByText(onlyCopy)).toBeInTheDocument();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    respond = () => {
      rows = [];
      return new HttpResponse(null, { status: 204 });
    };
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent.map(({ body }) => (body as { saw_held: boolean }).saw_held)).toEqual([true, false]);
  });

  it("says so also when the list is read again with the sheet open, and when it cannot be read", async () => {
    rows = [{ ...waiting, place: "held" }];
    const { client } = open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    rows = [waiting];
    await client.invalidateQueries({ queryKey: ["customers"] });
    expect((await form.findByText(moved)).closest("[tabindex='-1']")).toHaveFocus();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    expect(sent).toEqual([]);
    respond = () => {
      server.use(http.get("*/api/broker-requests", () => new HttpResponse(null, { status: 500 })));
      return HttpResponse.json({ error: { code: "conflict", field: null, message: "" } }, { status: 409 });
    };
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(form.getByRole("button", { name: "Apagar dados" }));
    expect(await form.findByText(/Não foi possível ver como ela ficou\. Feche e abra o pedido de novo\.$/)).toBeInTheDocument();
    expect(form.queryByText(moved)).not.toBeInTheDocument();
  });

  it("shows what leaves of the properties, sends only that, and asks again when it changed", async () => {
    items = { ...noItems, properties: [owned("casa", "IM-0001"), { ...owned("outra", "IM-0009"), has_other_owners: true }] };
    open(undefined, undefined, true);
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(await form.findByText("IM-0001, Casa")).toBeInTheDocument();
    const send = () => form.getByRole("button", { name: "Apagar dados" });
    expect(send()).toHaveAccessibleDescription(/Nestes imóveis não há outro proprietário/);
    // Another list read by itself: nothing is confirmed before it is read.
    await userEvent.type(form.getByLabelText("Senha atual"), "certa");
    items = { ...items, properties: [...items.properties, owned("lote", "IM-0003")] };
    act(() => void window.dispatchEvent(new Event("visibilitychange")));
    expect(await form.findByText("IM-0003, Casa")).toBeInTheDocument();
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    respond = () => {
      items = { ...items, properties: [...items.properties, owned("sala", "IM-0002")] };
      return HttpResponse.json({ error: { code: "conflict", field: null, message: "" } }, { status: 409 });
    };
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(send());
    // The notice of before has the same words.
    expect(await form.findByText("IM-0002, Casa")).toBeInTheDocument();
    const notice = form.getByText("O que será apagado mudou. Confira a lista e confirme de novo.");
    await waitFor(() => expect(notice.closest("[tabindex='-1']")).toHaveFocus());
    expect(form.getByLabelText("Senha atual")).toHaveValue("");
    expect(sent).toHaveLength(1);
    respond = () => new HttpResponse(null, { status: 204 });
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
    await userEvent.click(send());
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent.map(({ body }) => (body as { erased_property_ids: string[] }).erased_property_ids)).toEqual([["casa", "lote"], ["casa", "lote", "sala"]]);
  });

  it("offers no yes before what leaves was read, and reads nothing of it to refuse", async () => {
    let asked = 0;
    readsItems = () => {
      asked++;
      return new HttpResponse(null, { status: 500 });
    };
    open();
    await press("Recusar: pedido de Bia I.");
    await userEvent.click((await sheet("Recusar o pedido de Bia I.?")).getByRole("button", { name: "Cancelar" }));
    expect(asked).toBe(0);
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(await form.findByText("Não foi possível carregar o que será apagado.")).toBeInTheDocument();
    expect(form.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    readsItems = () => undefined;
    await userEvent.click(form.getByRole("button", { name: "Tentar novamente" }));
    expect(await form.findByLabelText("Senha atual")).toBeInTheDocument();
  });

  it("offers only to close when somebody else answered with the sheet open", async () => {
    const { client } = open();
    await press("Apagar dados: pedido de Bia I.");
    const form = await sheet("Apagar os dados de Bia I.?");
    await userEvent.type(await form.findByLabelText("Senha atual"), "certa");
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

it("takes the line of the first page away with the last answer", async () => {
  rows = [{ ...waiting, is_copy_erased: true }];
  server.use(
    http.get("*/api/owner-notices", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 }, waiting_in_departures: { customer_requests: rows.length, erasures_to_confirm: 0, deals_to_answer: 0 } }),
    ),
  );
  renderSignedIn(<><DeparturesBlock /><MemberDeparturesPage /></>, ["customer:read", "customer:manage"], "agency");
  expect(await screen.findByRole("region", { name: "Esperam por você em Quem saiu (1)" })).toBeInTheDocument();
  await press("Recusar: pedido de Bia I.");
  await userEvent.click((await sheet("Recusar o pedido de Bia I.?")).getByRole("button", { name: "Recusar pedido" }));
  await waitFor(() => expect(screen.queryByRole("region", { name: /^Esperam por você/ })).not.toBeInTheDocument());
});
