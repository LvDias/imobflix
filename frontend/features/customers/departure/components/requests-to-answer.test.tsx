import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey, replaceDocument, switchAccount } from "@/lib/session";
import { server } from "@/test/server";
import type { RequestToAnswer } from "../api/use-requests-to-answer";
import { RequestsToAnswerEntry } from "./requests-to-answer-entry";
import { RequestsToAnswerPage } from "./requests-to-answer-page";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
  switchAccount: vi.fn(),
}));

const base = { kind: "erasure", recorded_on: "2026-12-21", answer_until: "2099-01-02", is_attached: false } as const;
const contest: RequestToAnswer = {
  ...base,
  id: "da-equipe",
  customer_name: "Caio Exemplo",
  contest: { workspace_id: "conta", account_name: "Imobiliária Exemplo", reason: "Pediu por telefone." },
};
const departure: NonNullable<RequestToAnswer["departure"]> = {
  departure_id: "saida",
  agency_name: "Outra Imobiliária",
  contested_before: false,
  has_arrived: false,
  has_own_erasure_request: false,
  has_properties: false,
  is_held: false,
  was_removed: false,
};
const left: RequestToAnswer = { ...base, id: "de-quem-saiu", customer_name: "Bia I.", departure };
const arrived: RequestToAnswer = { ...left, answer_until: null, departure: { ...departure, has_arrived: true } };

let rows: RequestToAnswer[];
let sent: [string, unknown][];
let respond: (() => Response) | undefined;

beforeEach(() => {
  vi.mocked(replaceDocument).mockReset();
  vi.mocked(switchAccount).mockReset();
  window.history.replaceState(null, "", "/novos-termos/pedidos?voltar=%2Fclientes");
  rows = [];
  sent = [];
  respond = undefined;
  const answer = async ({ request }: { request: Request }) => {
    sent.push([new URL(request.url).pathname, await request.json()]);
    const done = request.url.endsWith("/contest")
      ? () => new HttpResponse(null, { status: 204 })
      : () => HttpResponse.json({ data: { kept_until: null, waits_for_rental: false } });
    const response = (respond ?? done)();
    if (response.ok) rows = rows.filter(({ id }) => !request.url.includes(id));
    return response;
  };
  server.use(
    http.get("*/api/me/requests-to-answer", () =>
      HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } }),
    ),
    http.post("*/api/erasure-requests/:id/contest", answer),
    http.post("*/api/departures/:id/requests/:request/answer", answer),
  );
});

function open(ui = <RequestsToAnswerPage />, outdated = true) {
  const pending_terms = { version: "1.1", effective_on: "2027-01-15", outdated, active_workspace_id: "conta", owns_an_account: false };
  // The page reads the person on opening.
  const Later = ({ children }: { children: React.ReactNode }) => children;
  const shown = renderSignedIn(<Later>{null}</Later>, []);
  shown.client.setQueryData(currentUserKey, (user: object | undefined) => ({ ...user, workspace: null, workspaces: undefined, pending_terms }));
  shown.rerender(<>{ui.type === RequestsToAnswerEntry && <h1 tabIndex={-1}>Novos Termos</h1>}{ui}<Toaster /></>);
  return shown;
}
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await button(name));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

describe("the entry in the new terms", () => {
  it("leads to the requests, and keeps the page that the person wanted", async () => {
    rows = [left];
    window.history.replaceState(null, "", "/novos-termos?voltar=%2Fclientes");
    open(<RequestsToAnswerEntry />);
    expect(await screen.findByText("Um cliente pediu para apagar ou corrigir dados. Você pode responder antes de aceitar.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Ver pedidos" })).toHaveAttribute("href", "/novos-termos/pedidos?voltar=%2Fclientes");
  });

  it("says that there may be one with a term when they cannot be read", async () => {
    server.use(http.get("*/api/me/requests-to-answer", () => new HttpResponse(null, { status: 500 })));
    open(<RequestsToAnswerEntry />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Pode haver um pedido com prazo.");
    rows = [left];
    server.use(
      http.get("*/api/me/requests-to-answer", () => HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total: 1 } })),
    );
    await press("Tentar novamente");
    expect(await screen.findByRole("link", { name: "Ver pedidos" })).toBeVisible();
  });

  it("shows nothing when nobody waits", async () => {
    let reads = 0;
    server.events.on("response:mocked", () => void reads++);
    open(<RequestsToAnswerEntry />);
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("the requests before the new terms", () => {
  it("opens the page that the person wanted when there is nothing to accept", async () => {
    open(<RequestsToAnswerPage />, false);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes"));
    expect(screen.queryByRole("heading", { name: "Pedidos de clientes" })).not.toBeInTheDocument();
  });

  it("contests in the active account, and the focus goes to the title when the row leaves", async () => {
    rows = [contest];
    open();
    expect(await screen.findByText("Feito em 21/12/2026, na conta Imobiliária Exemplo.")).toBeVisible();
    expect(screen.getByText("Motivo do pedido: Pediu por telefone.")).toBeVisible();
    expect(screen.queryByText(/você passa para a conta/)).not.toBeInTheDocument();
    await press("Contestar: os dados de Caio Exemplo");
    const form = await sheet("Contestar o pedido");
    expect(form.getByText(/Se não anexar, nada é apagado\./)).toBeVisible();
    await userEvent.type(form.getByLabelText("Motivo da contestação"), "Ainda atendo");
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    expect(await screen.findByText("Nenhum pedido espera a sua resposta.")).toBeVisible();
    expect(sent).toEqual([["/api/erasure-requests/da-equipe/contest", { reason: "Ainda atendo", is_attached: false }]]);
    expect(switchAccount).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Pedidos de clientes" })).toHaveFocus());
  });

  it("reads the warning again before a new click when the written request came meanwhile", async () => {
    rows = [contest];
    respond = () => HttpResponse.json({ error: { code: "conflict", message: "Erro", field: null } }, { status: 409 });
    open();
    await press(/^Contestar/);
    const form = await sheet("Contestar o pedido");
    await userEvent.type(form.getByLabelText("Motivo da contestação"), "Ainda atendo");
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    expect(await form.findByText(/não impede que os dados sejam apagados/)).toBeVisible();
    expect(form.getByLabelText("Motivo da contestação")).toHaveValue("Ainda atendo");
    expect(sent).toHaveLength(1);
    await userEvent.click(form.getByRole("button", { name: "Enviar contestação" }));
    await waitFor(() => expect(sent[1]?.[1]).toEqual({ reason: "Ainda atendo", is_attached: true }));
  });

  it("changes the account before anything is typed, and comes back to the same request", async () => {
    rows = [{ ...contest, contest: { ...contest.contest!, workspace_id: "outra-conta" } }];
    open();
    expect(await screen.findByText("Para contestar, você passa para a conta Imobiliária Exemplo.")).toBeVisible();
    await press(/^Contestar/);
    expect(switchAccount).toHaveBeenCalledExactlyOnceWith("outra-conta", "/novos-termos/pedidos?contestar=da-equipe");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("never says that the account did not change when the answer was lost", async () => {
    rows = [{ ...contest, contest: { ...contest.contest!, workspace_id: "outra-conta" } }];
    vi.mocked(switchAccount).mockRejectedValue(new Error("rede"));
    open();
    await press(/^Contestar/);
    expect(await screen.findByText("Não deu para confirmar se a conta foi trocada. Verifique sua conexão e tente de novo.")).toBeVisible();
    expect(await button(/^Contestar/)).toHaveAttribute("aria-disabled", "false");
  });

  it.each([
    ["conta", true],
    ["outra-conta", false],
  ])("back from the change, opens the request only in its account: %s", async (workspace_id, opens) => {
    rows = [{ ...contest, contest: { ...contest.contest!, workspace_id } }];
    window.history.replaceState(null, "", "/novos-termos/pedidos?contestar=da-equipe&voltar=%2Fclientes");
    open();
    await button(/^Contestar/).catch(() => screen.findByRole("dialog"));
    await waitFor(() => expect(window.location.search).toBe("?voltar=%2Fclientes"));
    if (opens) expect(await screen.findByRole("dialog", { name: "Contestar o pedido" })).toBeVisible();
    else expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it.each([
    [1, true],
    [21, false],
  ])("back from the change, says that the request is no longer open only when no other page may have it: %i", async (total, says) => {
    rows = [left];
    server.use(
      http.get("*/api/me/requests-to-answer", () => HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total } })),
    );
    window.history.replaceState(null, "", "/novos-termos/pedidos?contestar=da-equipe");
    open();
    await waitFor(() => expect(window.location.search).toBe(""));
    if (says) expect(await screen.findByText("Este pedido não está mais aberto.")).toBeVisible();
    else expect(screen.queryByText("Este pedido não está mais aberto.")).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("erases what waits outside the agency with the password, and says the fixed sentence about rentals", async () => {
    rows = [{ ...left, departure: { ...departure, has_properties: true } }];
    open();
    expect(await screen.findByText("Feito em 21/12/2026. Você saiu de Outra Imobiliária.")).toBeVisible();
    await press(/^Apagar/);
    const form = await sheet("Apagar os dados de Bia I.?");
    expect(form.getByText(/locação/)).toBeVisible();
    await userEvent.type(form.getByLabelText("Senha atual"), "senha-de-teste");
    await userEvent.click(form.getByRole("button", { name: /^Apagar/ }));
    await waitFor(() =>
      expect(sent).toEqual([
        ["/api/departures/saida/requests/de-quem-saiu/answer", { answer: "done", current_password: "senha-de-teste", saw_arrival: false }],
      ]),
    );
  });

  it("only lets contest who arrived whole, and has no way to the record", async () => {
    rows = [arrived];
    open();
    expect(await screen.findByText(/é preciso aceitar os novos Termos e usar Anonimizar no cadastro/)).toBeVisible();
    expect(await button(/^Contestar/)).toBeVisible();
    expect(screen.queryByRole("button", { name: /apag/i })).not.toBeInTheDocument();
    expect(screen.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(["/novos-termos?voltar=%2Fclientes"]);
  });

  it("only records the answer about one item of who arrived", async () => {
    rows = [{ ...arrived, block: "document", document_kind: "identity" }];
    open();
    expect(await screen.findByText(/“Já apaguei” só registra a resposta\./)).toBeVisible();
    await press(/^Já apaguei/);
    const form = within(await screen.findByRole("dialog"));
    expect(form.getByText("Isto só registra a resposta: nada é apagado por aqui.")).toBeVisible();
  });

  it("records a correction of who arrived, says that the record needs the acceptance, and never loses the focus", async () => {
    rows = [{ ...arrived, kind: "correction", departure: { ...arrived.departure!, note: "O nome está errado" } }];
    open();
    expect(await screen.findByText("O que corrigir: O nome está errado")).toBeVisible();
    expect(screen.getByText(/Para corrigir o cadastro, é preciso aceitar os novos Termos\./)).toBeVisible();
    await press(/^Já resolvi/);
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Já resolvi" }));
    expect(await screen.findByText("Nenhum pedido espera a sua resposta.")).toBeVisible();
    expect(sent).toEqual([["/api/departures/saida/requests/de-quem-saiu/answer", { answer: "done", saw_arrival: true }]]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Pedidos de clientes" })).toHaveFocus());
  });

  it("says that a correction is no longer open when it left the list without this answer", async () => {
    rows = [{ ...left, kind: "correction", answer_until: null, departure: { ...departure, note: "O nome está errado" } }];
    respond = () => {
      rows = [];
      return HttpResponse.json({ error: { code: "refused", message: "Este pedido já foi respondido.", field: null } }, { status: 409 });
    };
    open();
    await press(/^Já resolvi/);
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Já resolvi" }));
    expect(await screen.findByText("Este pedido não está mais aberto.")).toBeVisible();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Pedidos de clientes" })).toHaveFocus());
  });

  it("says that the requests could not be read", async () => {
    server.use(http.get("*/api/me/requests-to-answer", () => new HttpResponse(null, { status: 500 })));
    open();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível carregar os pedidos de clientes. Pode haver um com prazo.");
    expect(screen.queryByText("Nenhum pedido espera a sua resposta.")).not.toBeInTheDocument();
  });
});
