import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { Activity } from "react";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { ContactsPage } from "./contacts-page";
import { NoticesPage } from "./notices-page";
import { list, refuse } from "./test-support";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn() }), usePathname: () => "/clientes" }));

type Schemas = components["schemas"];
type Notice = Schemas["OwnerNoticeDto"];
type About = Schemas["NoticeAboutDto"];

const read = ["customer:read"];
const about = (over: Partial<About> = {}): About => ({
  contact_id: "bia",
  contact_name: "Bia Inventada",
  is_contact_removed: false,
  deal: null,
  fields: [],
  previous: null,
  ...over,
});
const notice = (id: string, over: Partial<Notice> = {}): Notice => ({
  id,
  kind: "contact_edited",
  actor_id: "ana",
  left_deal: false,
  waits_in_departures: false,
  is_seen: true,
  occurred_at: "2026-12-23T17:32:00Z",
  about: about(),
  ...over,
});

let notices: Notice[];
let total: number | undefined;
let marked: string[][];
let asked: string[];
let answerMark: () => Response;

beforeEach(() => {
  notices = [];
  total = undefined;
  marked = [];
  asked = [];
  answerMark = () => new HttpResponse(null, { status: 204 });
  serveMembers([{ ...member("ana", "Ana Exemplo"), role: "owner" }, member("caio", "Caio Teste", true)]);
  server.use(
    http.get("*/api/ownership-requests", () => list([], 0)),
    http.get("*/api/owner-notices", ({ request }) => {
      const query = new URL(request.url).searchParams;
      asked.push(query.toString());
      if (query.has("unseen")) return list(notices.filter(({ is_seen }) => !is_seen));
      return list(notices, total);
    }),
    http.post("*/api/owner-notices/seen", async ({ request }) => {
      const { ids } = (await request.json()) as { ids: string[] };
      marked.push(ids);
      const response = answerMark();
      if (response.ok) notices = notices.map((one) => (ids.includes(one.id) ? { ...one, is_seen: true } : one));
      return response;
    }),
  );
});
afterEach(() => {
  vi.restoreAllMocks();
});

const open = (kind: "agency" | "individual" = "agency", search = "", permissions = read, hasProperties = false) =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={search} hasMemory>
      <NoticesPage />
    </NuqsTestingAdapter>,
    permissions,
    kind,
    hasProperties,
  );
const item = async (text: string | RegExp) => within((await screen.findByText(text)).closest("li")!);
const tab = (name: string) => screen.findByRole("link", { name });

describe("notices", () => {
  it.each<[Schemas["OwnerNoticeKindDto"], string[], string, string]>([
    ["contact_edited", ["whatsapp", "document"], "Cadastro alterado: WhatsApp, CPF ou CNPJ", ""],
    ["contact_merged", [], "Outro cadastro unido a este", ""],
    ["contact_assigned", [], "Responsável pelo cliente alterado", "#atendimento"],
    ["contact_exported", [], "Dados do cliente exportados", ""],
    ["deal_edited", ["due_on"], "Negócio alterado: prazo", ""],
    ["deal_moved", [], "Negócio mudou de etapa", ""],
    ["deal_closed", [], "Negócio fechado", ""],
    ["deal_lost", [], "Negócio perdido", ""],
    ["deal_reopened", [], "Negócio reaberto", ""],
    ["request_opened", [], "Pedido para mudar quem trouxe o cliente", "#atendimento"],
    ["request_accepted", [], "Pedido para mudar quem trouxe o cliente: aceito", "#atendimento"],
    ["request_refused", [], "Pedido para mudar quem trouxe o cliente: recusado", "#atendimento"],
    ["request_cancelled", [], "Pedido para mudar quem trouxe o cliente: cancelado", "#atendimento"],
  ])("says what %s is, who did it and when", async (kind, fields, title, anchor) => {
    const deal = kind === "deal_edited" ? { id: "negocio", property_title: "Casa Inventada" } : null;
    notices = [notice("1", { kind, about: about({ fields, deal }) })];
    open();
    const one = await item(title);
    expect(one.getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", `/clientes/bia${anchor}`);
    await waitFor(() => expect(one.getByText(/14:32/).closest("p")).toHaveTextContent("Ana Exemplo · 23/12/2026 14:32"));
    if (deal) expect(one.getByRole("link", { name: "Casa Inventada" })).toHaveAttribute("href", "/negocios/negocio");
    expect(Boolean(one.queryByText("Negócio que você não acompanha mais"))).toBe(kind.startsWith("deal_") && !deal);
  });

  it.each<[Schemas["OwnerNoticeKindDto"], string, string]>([
    ["erasure_requested", "Pedido para apagar dados do cliente", ""],
    ["erasure_contested", "Pedido para apagar dados do cliente: contestado", ""],
    ["erasure_attached", "Pedido escrito anexado ao pedido para apagar dados", ""],
    ["erasure_term_ending", "O prazo para anexar o pedido escrito está acabando", ""],
    ["erasure_question", "Um pedido para apagar dados espera resposta", ""],
    ["erasure_retained", "Pedido para apagar dados: guardado por enquanto", ""],
    ["erasure_cancelled", "Pedido para apagar dados do cliente: cancelado", "?situacao=cancelados"],
    ["erasure_fallen", "Pedido para apagar dados do cliente: encerrado sem o documento", "?situacao=encerrados-sem-documento"],
    ["erasure_applied", "Dados do cliente apagados", "?situacao=dados-apagados"],
  ])("takes %s to the list where its request is", async (kind, title, situation) => {
    notices = [notice("1", { kind, about: null })];
    open();
    const one = await item(title);
    expect(one.getByRole("link", { name: "Ver pedido" })).toHaveAttribute("href", `/clientes/apagamentos${situation}`);
    // Nothing is left of who was erased.
    expect(Boolean(one.queryByText("Cliente que você não atende mais"))).toBe(kind !== "erasure_applied");
  });

  it.each([
    ["the request, for a customer in the account", { about: about() }, "Bia Inventada", ["/clientes/bia", "/clientes/apagamentos"]],
    ["the requests, when it was confirmed and nobody is named", { about: null }, "", ["/clientes/apagamentos"]],
    ["Quem saiu, with the copy still there", { about: about(), waits_in_departures: true }, "Bia Inventada", ["/configuracoes/membros/saidas"]],
    ["Quem saiu, without a name", { about: null, waits_in_departures: true }, "Cliente que saiu com um corretor", ["/configuracoes/membros/saidas"]],
  ])("takes what has to be checked again to %s", async (_, over, name, paths) => {
    notices = [notice("1", { kind: "erasure_items", ...over })];
    open();
    const one = await item("O que será apagado mudou. Confira para continuar.");
    expect(one.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(paths);
    if (name) expect(one.getByText(name)).toBeInTheDocument();
    else expect(one.queryByText(/^Cliente que/)).not.toBeInTheDocument();
    expect(one.queryByText("Cliente que você não atende mais")).not.toBeInTheDocument();
  });

  it("names a removed customer without a link, because there is no record to open", async () => {
    notices = [notice("1", { kind: "contact_exported", about: about({ is_contact_removed: true }) })];
    open();
    const one = await item("Dados do cliente exportados");
    expect(one.getByText("Bia Inventada")).toBeInTheDocument();
    expect(one.queryByRole("link")).not.toBeInTheDocument();
  });

  it("says Sistema without an author, and names who left the account", async () => {
    notices = [
      notice("1", { kind: "request_cancelled", actor_id: null }),
      notice("2", { kind: "contact_exported", actor_id: "saiu" }),
    ];
    open();
    expect((await item(/: cancelado$/)).getByText(/^Sistema/)).toBeInTheDocument();
    const left = await item("Dados do cliente exportados");
    await waitFor(() => expect(left.getByText(/^Pessoa que saiu da conta/)).toBeInTheDocument());
  });

  it("says under the list that the names failed, and only when a notice has a name to show", async () => {
    server.use(http.get("*/api/members", () => HttpResponse.json({ error: { code: "not_found", message: "Não existe" } }, { status: 404 })));
    notices = [notice("1", { kind: "request_cancelled", actor_id: null }), notice("2")];
    const { unmount } = open();
    const failure = await screen.findByText("Não foi possível carregar os nomes.");
    const last = screen.getAllByRole("listitem").at(-1)!;
    expect(last.compareDocumentPosition(failure)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    unmount();

    notices = [notice("1", { kind: "request_cancelled", actor_id: null })];
    const client = open().client;
    await screen.findByText(/^Sistema/);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.queryByText("Não foi possível carregar os nomes.")).not.toBeInTheDocument();
  });

  it("tells nothing about a customer the reader no longer sees", async () => {
    notices = [notice("1", { kind: "deal_edited", about: null, left_deal: true })];
    open();
    const one = await item("Negócio alterado");
    expect(one.getByText("Cliente que você não atende mais")).toBeInTheDocument();
    expect(one.getByText("Você não é mais responsável por este negócio.")).toBeInTheDocument();
    expect(one.queryByRole("link")).not.toBeInTheDocument();
    expect(one.queryByText("Negócio que você não acompanha mais")).not.toBeInTheDocument();
  });

  it("shows only the replaced values that came, as text, and says that they go away", async () => {
    notices = [
      notice("1", { about: about({ fields: ["whatsapp"], previous: { name: null, whatsapp: "+5562999990000" } }) }),
      notice("2", { kind: "contact_merged", about: about({ previous: { name: "Beatriz Antiga", email: "bia@exemplo.com" } }) }),
    ];
    open();
    const edited = await item("Cadastro alterado: WhatsApp");
    expect(edited.getAllByRole("term").map((term) => term.textContent)).toEqual(["WhatsApp anterior:"]);
    expect(edited.getByRole("definition")).toHaveTextContent("(62) 99999-0000");
    const merged = await item("Outro cadastro unido a este");
    expect(merged.getAllByRole("term").map((term) => term.textContent)).toEqual([
      "Nome que ficou de fora:",
      "E-mail que ficou de fora:",
    ]);
    expect(merged.getAllByRole("link")).toHaveLength(1);
    expect(screen.getAllByText(/^Os valores anteriores somem/)).toHaveLength(1);
  });

  it("does not break with a kind from a newer server", async () => {
    notices = [notice("1", { kind: "algo_novo" as never })];
    open();
    expect(await screen.findByText("Mudança em um cliente seu")).toBeInTheDocument();
    expect(screen.queryByText(/^Os valores anteriores somem/)).not.toBeInTheDocument();
  });
});

describe("notices of a property", () => {
  const property = (over: Partial<Schemas["NoticePropertyDto"]> = {}): Schemas["NoticePropertyDto"] => ({
    property_id: "imovel",
    code: "IM-0042",
    title: "Casa Inventada",
    is_property_removed: false,
    sections: [],
    ...over,
  });
  const inProperties = [...read, "property:read"];

  it.each<[string, Partial<Notice>, string]>([
    [
      "every section",
      { property: property({ sections: ["data", "price", "registry_number", "photos", "files", "authorization", "rental"] }) },
      "Imóvel alterado: dados, preço, matrícula, fotos, arquivos, autorização, locação",
    ],
    ["a section of a newer server", { property: property({ sections: ["algo_novo" as never] }) }, "Imóvel alterado"],
    ["the situation", { kind: "property_status_changed", property: property() }, "Situação do imóvel alterada"],
    ["a kind of a newer server", { kind: "algo_novo" as never, property: property() }, "Mudança em um imóvel seu"],
  ])("says %s, with the link to it, who and when", async (_, over, title) => {
    notices = [notice("1", { kind: "property_edited", about: null, ...over })];
    open("agency", "", inProperties, true);
    const one = await item(title);
    expect(one.getByRole("link", { name: "IM-0042 · Casa Inventada" })).toHaveAttribute("href", "/imoveis/imovel");
    await waitFor(() => expect(one.getByText(/14:32/).closest("p")).toHaveTextContent("Ana Exemplo · 23/12/2026 14:32"));
    expect(one.queryByText(/Cliente que você/)).not.toBeInTheDocument();
  });

  it("names a removed one without a link", async () => {
    notices = [notice("1", { kind: "property_edited", about: null, property: property({ is_property_removed: true, sections: ["price"] }) })];
    open("agency", "", inProperties, true);
    const one = await item("Imóvel alterado: preço");
    expect(one.getByText("IM-0042 · Casa Inventada")).toBeInTheDocument();
    expect(one.queryByRole("link")).not.toBeInTheDocument();
  });

  it("tells nothing about one the reader no longer sees", async () => {
    notices = [notice("1", { kind: "property_edited", about: null, property: null })];
    open("agency", "", inProperties, true);
    const one = await item("Imóvel alterado");
    expect(one.getByText("Imóvel que não está mais disponível para você")).toBeInTheDocument();
    expect(one.queryByRole("link")).not.toBeInTheDocument();
  });

  it.each([
    ["with", true, "Avisos", "em imóveis seus", "ou um imóvel seu, o aviso"],
    ["without", false, "Avisos sobre os seus clientes", "em pedidos de que você participa", "que você trouxe, o aviso"],
  ])("speaks of properties only %s Imóveis", async (_, hasProperties, title, description, empty) => {
    open("agency", "", inProperties, hasProperties);
    expect(await screen.findByText(new RegExp(empty))).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    expect(screen.getByText(new RegExp(description))).toBeInTheDocument();
  });
});

describe("seen", () => {
  it("marks once what was shown, and keeps Novo while the person reads", async () => {
    notices = [notice("1", { is_seen: false }), notice("2"), notice("3", { is_seen: false })];
    const { client, unmount } = open();
    expect(await screen.findAllByText("Novo")).toHaveLength(2);
    await waitFor(() => expect(marked).toEqual([["1", "3"]]));
    await tab("Avisos");
    expect(screen.getAllByText("Novo")).toHaveLength(2);
    await act(() => client.refetchQueries({ queryKey: ["customers", "owner-notices"] }));
    expect(screen.getAllByText("Novo")).toHaveLength(2);
    expect(marked).toHaveLength(1);
    unmount();
    open();
    await screen.findAllByText("Cadastro alterado");
    expect(screen.queryByText("Novo")).not.toBeInTheDocument();
  });

  it("waits until the tab is visible", async () => {
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    notices = [notice("1", { is_seen: false })];
    open();
    await screen.findByText("Novo");
    await tab("Avisos (1)");
    expect(marked).toEqual([]);
    visibility.mockReturnValue("visible");
    act(() => void document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await waitFor(() => expect(marked).toEqual([["1"]]));
  });

  it("waits for the network, and goes by itself", async () => {
    onTestFinished(() => onlineManager.setOnline(true));
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    notices = [notice("1", { is_seen: false })];
    open();
    await screen.findByText("Novo");
    onlineManager.setOnline(false);
    visibility.mockReturnValue("visible");
    act(() => void document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(marked).toEqual([]);
    act(() => onlineManager.setOnline(true));
    await waitFor(() => expect(marked).toEqual([["1"]]));
  });

  it("sends nothing while the link of the e-mail asks for the account, and once after it", async () => {
    notices = [notice("1", { is_seen: false })];
    const page = (search: string) => (
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <NoticesPage />
      </NuqsTestingAdapter>
    );
    const { rerender } = renderSignedIn(page("?conta=outra"), read, "agency");
    await screen.findByText("Novo");
    await tab("Avisos (1)");
    act(() => void document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
    expect(marked).toEqual([]);
    rerender(page(""));
    await waitFor(() => expect(marked).toEqual([["1"]]));
    await tab("Avisos");
    expect(marked).toHaveLength(1);
  });

  it("says nothing when it fails, and tries on the next visit", async () => {
    answerMark = () => refuse(500);
    notices = [notice("1", { is_seen: false })];
    const first = open();
    await waitFor(() => expect(marked).toHaveLength(1));
    await act(() => first.client.refetchQueries({ queryKey: ["customers", "owner-notices"] }));
    expect(marked).toHaveLength(1);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(await tab("Avisos (1)")).toHaveAttribute("aria-current", "page");
    first.unmount();
    open();
    await waitFor(() => expect(marked).toHaveLength(2));
  });

  it.each([
    ["marked", 204, 0, 1],
    ["not marked", 500, 1, 2],
  ])("starts a new visit when the page is kept by Next and they were %s", async (_, status, news, sends) => {
    answerMark = () => (status === 204 ? new HttpResponse(null, { status }) : refuse(status));
    notices = [notice("1", { is_seen: false })];
    const page = (mode: "visible" | "hidden") => (
      <NuqsTestingAdapter>
        <Activity mode={mode}>
          <NoticesPage />
        </Activity>
      </NuqsTestingAdapter>
    );
    const { rerender } = renderSignedIn(page("visible"), read, "agency");
    await screen.findByText("Novo");
    await waitFor(() => expect(marked).toHaveLength(1));
    await tab(status === 204 ? "Avisos" : "Avisos (1)");
    rerender(page("hidden"));
    rerender(page("visible"));
    await waitFor(() => expect(marked).toHaveLength(sends));
    expect(screen.queryAllByText("Novo")).toHaveLength(news);
  });

  it.each([
    [false, "Avisos sobre os seus clientes, 1 novo"],
    [true, "Avisos, 1 novo"],
  ])("is not changed by the number in Clientes (with Imóveis: %s)", async (hasProperties, name) => {
    notices = [notice("1", { is_seen: false })];
    server.use(
      http.get("*/api/contacts", () => list([], 0)),
      http.get("*/api/labels", () => HttpResponse.json({ data: [] })),
    );
    renderSignedIn(
      <NuqsTestingAdapter>
        <ContactsPage />
      </NuqsTestingAdapter>,
      [...read, "property:read"],
      "agency",
      hasProperties,
    );
    const link = await tab(name);
    expect(link).toHaveTextContent("Avisos (1)");
    expect(link).toHaveAttribute("href", "/clientes/avisos");
    expect(marked).toEqual([]);
  });
});

describe("states", () => {
  it("asks for nothing in an individual account", async () => {
    open("individual");
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("says that there is none yet", async () => {
    open();
    expect(await screen.findByText("Nenhum aviso ainda")).toBeInTheDocument();
    expect(marked).toEqual([]);
  });

  it("tries again after a failure, with the tabs in place", async () => {
    server.use(http.get("*/api/owner-notices", () => refuse(500)));
    open();
    expect(await screen.findByText("Não foi possível carregar os avisos.")).toBeInTheDocument();
    expect(await tab("Avisos")).toBeInTheDocument();
    server.use(http.get("*/api/owner-notices", () => list([notice("1")])));
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByText("Cadastro alterado")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });

  it("changes page with the focus on the title, and leaves a page past the end", async () => {
    notices = [notice("1")];
    total = 21;
    open("agency", "?pagina=9");
    await waitFor(() => expect(asked).toContain("page=2&per_page=20"));
    await userEvent.click(await screen.findByRole("button", { name: "Anterior" }));
    await waitFor(() => expect(asked).toContain("page=1&per_page=20"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });
});

it("leads owner and admin to the requests that who left recorded, without naming the customer", async () => {
  notices = [notice("1", { kind: "customer_request", actor_id: null })];
  renderSignedIn(<NuqsTestingAdapter><NoticesPage /></NuqsTestingAdapter>, read, "agency");
  expect(await screen.findByText("Pedido de cliente registrado por um corretor que saiu")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ver pedidos de clientes" })).toHaveAttribute("href", "/configuracoes/membros/saidas");
  expect(screen.queryByText("Bia Inventada")).not.toBeInTheDocument();
});
