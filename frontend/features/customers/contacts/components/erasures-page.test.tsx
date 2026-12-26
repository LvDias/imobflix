import { onlineManager } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { member, renderSignedIn, sendFilesNatively, serveMembers } from "@/features/customers/shared/components/test-support";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { ErasureSheet } from "./erasure-sheets";
import { ErasuresPage } from "./erasures-page";
import { list, refuse } from "./test-support";

const row = (id: string, over: Partial<ErasureRequest> = {}): ErasureRequest => ({
  id,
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
  can_answer_closing: false,
  closings: [],
  is_late: false,
  nobody_can_answer: false,
  waits_for_answer: false,
  waits_for_property_copy: false,
  ...over,
});
const closed = { closed_at: "2027-01-05T15:00:00Z" };

let rows: ErasureRequest[];
let asked: (string | null)[];

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-02T12:00:00-03:00") });
  rows = [];
  asked = [];
  serveMembers([{ ...member("ana", "Ana Exemplo", true), role: "owner" }, member("caio", "Caio Teste")]);
  server.use(
    http.get("*/api/ownership-requests", () => list([], 0)),
    http.get("*/api/owner-notices", () => list([], 0)),
    http.get("*/api/erasure-requests", ({ request }) => {
      const query = new URL(request.url).searchParams;
      if (query.has("answerable")) return list([], 12);
      asked.push(query.get("status"));
      return list(rows);
    }),
  );
});
afterEach(() => vi.useRealTimers());

const open = (search = "", kind: "agency" | "individual" = "agency") =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={search} hasMemory>
      <ErasuresPage />
      <Toaster />
    </NuqsTestingAdapter>,
    ["customer:read"],
    kind,
  );
const items = async () =>
  (await screen.findAllByRole("heading", { level: 2 })).map((heading) => heading.closest("li") as HTMLElement);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

describe("requests to erase", () => {
  it("tells what each one erases and how it stands", async () => {
    rows = [
      row("1", { reason: "<b>Pediu</b>\npor e-mail", contested_at: "2027-01-01T15:00:00Z", attach_until: "2027-01-13", contest_reason: "Ainda atendo" }),
      row("2", { block: "document", status: "applied", ...closed }),
      row("3", { status: "applied", contact_name: null, ...closed }),
      row("4", { document_id: "arquivo", status: "cancelled", contact_name: null, ...closed }),
      row("6", { status: "cancelled", closed_by_id: "ana", ...closed }),
      row("5", { status: "fallen", attach_until: "2027-01-04", ...closed }),
    ];
    open("?situacao=todos");
    const [first, second, third, fourth, sixth, fifth] = await items();
    await within(first).findByText(/Ana Exemplo/);
    expect(first).toHaveTextContent("Apagar todos os dados do cliente");
    expect(first).toHaveTextContent("Ana Exemplo (você) pediu em 29/12/2026.");
    expect(first).toHaveTextContent("Motivo: <b>Pediu</b> por e-mail");
    expect(first).toHaveTextContent("Caio Teste contestou em 01/01/2027.");
    expect(first).toHaveTextContent("Motivo da contestação: Ainda atendo");
    expect(within(first).getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
    expect(second).toHaveTextContent("Apagar CPF ou CNPJ");
    expect(second).toHaveTextContent("Dados apagados em 05/01/2027.");
    expect(third).not.toHaveTextContent("Cliente que você não atende mais");
    expect(fourth).toHaveTextContent("Apagar um arquivo");
    expect(fourth).toHaveTextContent("Cliente que você não atende mais");
    expect(fourth).toHaveTextContent("Cancelado em 05/01/2027. Nada foi apagado.");
    expect(sixth).toHaveTextContent("Cancelado por Ana Exemplo (você) em 05/01/2027. Nada foi apagado.");
    expect(fifth).toHaveTextContent("Encerrado em 05/01/2027, porque o pedido escrito não foi anexado até 04/01/2027.");
    expect(screen.queryByRole("button", { name: /pedido/i })).not.toBeInTheDocument();
    expect(asked).toEqual([null]);
  });

  it("says under the list that the names failed", async () => {
    server.use(http.get("*/api/members", () => refuse(500)));
    rows = [row("1")];
    open();
    const failure = await screen.findByText("Não foi possível carregar os nomes.");
    expect((await screen.findByText("Bia Inventada")).compareDocumentPosition(failure)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("says that only the copy of the agency goes when the customer left, and never links to them", async () => {
    const copy = { is_only_agency_copy: true };
    rows = [row("1", copy), row("2", { ...copy, contact_name: null }), row("3", { ...copy, ...closed, contact_name: null, status: "applied" })];
    open();
    expect(await screen.findByText("Bia Inventada")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument();
    expect(screen.getByText("Cliente que saiu da imobiliária")).toBeInTheDocument();
    expect(screen.getByText(/^A cópia que ficou na imobiliária foi apagada em 05\/01\/2027\./)).toBeInTheDocument();
  });

  it("names a removed customer without a link, because the record no longer opens", async () => {
    rows = [row("1", { is_contact_removed: true })];
    open();
    const [item] = await items();
    expect(item).toHaveTextContent("Bia Inventada");
    expect(within(item).queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument();
  });

  it("speaks to the broker, who may contest without seeing the customer any more", async () => {
    serveMembers([member("ana", "Ana Exemplo"), member("caio", "Caio Teste", true)]);
    rows = [row("1", { can_contest: true, contact_name: null })];
    open();
    expect(await screen.findByText("Você pode contestar até o fim do dia 03/01/2027.")).toBeInTheDocument();
    expect(screen.getByText(/foi quem trouxe. Ainda pode contestar/)).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Apagar dados (12)" })).toHaveAttribute("aria-current", "page");
    expect(asked).toEqual(["open"]);
  });

  it("cancels after a question, says that nothing was erased and keeps the focus on the page", async () => {
    rows = [row("1", { can_cancel: true })];
    const cancelled = vi.fn(() => {
      rows = [];
      return new HttpResponse(null, { status: 204 });
    });
    server.use(http.post("*/api/erasure-requests/1/cancel", cancelled));
    open();
    await press("Cancelar pedido");
    const question = within(await screen.findByRole("alertdialog", { name: "Cancelar o pedido?" }));
    expect(question.getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(cancelled).not.toHaveBeenCalled();
    await userEvent.click(question.getByRole("button", { name: "Cancelar pedido" }));
    expect(await screen.findByText("Pedido cancelado. Nada foi apagado.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhum pedido em aberto")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("says why it was not cancelled, and reads the list again", async () => {
    rows = [row("1", { can_cancel: true })];
    server.use(http.post("*/api/erasure-requests/1/cancel", () => refuse(409, "Este pedido já terminou.", null, "refused")));
    open();
    await press("Cancelar pedido");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar pedido" }));
    expect(await screen.findByText("Este pedido já terminou.")).toBeInTheDocument();
    await waitFor(() => expect(asked).toHaveLength(2));
  });

  const doubt =
    "Não deu para confirmar se o pedido de 29/12/2026 para apagar dados foi cancelado. Verifique sua conexão e confira em Pedidos para apagar dados antes de repetir.";
  it.each([
    ["a person cancelled it", "cancelled", "ana", "Pedido cancelado. Nada foi apagado."],
    ["the system did, after erasing another way", "cancelled", null, doubt],
    ["it is still open", "open", null, doubt],
  ] as const)("without an answer to the cancel, reads it now: %s", async (_, status, closed_by_id, text) => {
    rows = [row("1", { can_cancel: true })];
    server.use(
      http.post("*/api/erasure-requests/1/cancel", () => {
        server.use(
          http.get("*/api/erasure-requests", ({ request }) => {
            const asked = new URL(request.url).searchParams.get("status");
            return list(asked === status ? [row("1", { can_cancel: status === "open", status, closed_by_id })] : []);
          }),
        );
        return HttpResponse.error();
      }),
    );
    open();
    await press("Cancelar pedido");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar pedido" }));
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("opens the document in another tab", async () => {
    const tab = { opener: window, location: { replace: vi.fn() }, close: vi.fn() };
    const openTab = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    server.use(
      http.post("*/api/erasure-requests/1/attachment/reveals", () =>
        HttpResponse.json({ data: { url: "https://arquivos.exemplo.com/pedido" } }),
      ),
    );
    rows = [row("1", { can_open_document: true })];
    open();
    await press("Abrir pedido escrito (nova aba)");
    await waitFor(() => expect(tab.location.replace).toHaveBeenCalledWith("https://arquivos.exemplo.com/pedido"));
    expect(tab.opener).toBeNull();
    openTab.mockRestore();
  });

  it("changes the situation, and shows all from the empty list", async () => {
    open();
    expect(await screen.findByText("Nenhum pedido em aberto")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Situação" }), "Encerrados sem documento");
    expect(await screen.findByText("Nenhum pedido nesta situação")).toBeInTheDocument();
    await press("Ver todos os pedidos");
    expect(await screen.findByText("Nenhum pedido ainda")).toBeInTheDocument();
    expect(asked).toEqual(["open", "fallen", null]);
  });

  it("asks nothing in an individual account", async () => {
    open("", "individual");
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("opens each situation that the notices link to", async () => {
    for (const [slug, status] of [["dados-apagados", "applied"], ["cancelados", "cancelled"], ["encerrados-sem-documento", "fallen"]]) {
      const { unmount } = open(`?situacao=${slug}`);
      await waitFor(() => expect(asked.at(-1)).toBe(status));
      unmount();
    }
  });
});

describe("contesting", () => {
  const sheet = async () => within(await screen.findByRole("dialog", { name: "Contestar o pedido" }));
  const reason = () => screen.getByRole("textbox", { name: "Motivo da contestação" });
  const attached = { attached_at: "2027-01-01T15:00:00Z", attached_by_id: "ana" };
  let sent: unknown[];
  let answer: () => Response;

  beforeEach(() => {
    sent = [];
    answer = () => new HttpResponse(null, { status: 204 });
    serveMembers([member("ana", "Ana Exemplo"), member("caio", "Caio Teste", true)]);
    rows = [row("1", { can_contest: true })];
    server.use(
      http.post("*/api/erasure-requests/1/contest", async ({ request }) => {
        sent.push(await request.json());
        return answer();
      }),
    );
  });

  it("reads the request again before it can be sent, and lands on the request", async () => {
    open();
    await press("Contestar");
    await userEvent.click(await (await sheet()).findByRole("button", { name: "Enviar contestação" }));
    expect(asked).toHaveLength(2);
    expect(await screen.findByText("Diga por que você contesta.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(reason(), "Ainda atendo");
    await press("Enviar contestação");
    expect(await screen.findByText("Contestação enviada.")).toBeInTheDocument();
    expect(sent).toEqual([{ reason: "Ainda atendo", is_attached: false }]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2 })).toHaveFocus());
  });

  it("starts empty when it opens on another request before the last one left the screen", async () => {
    rows = [row("1", { can_contest: true }), row("2", { can_contest: true, block: "rg" })];
    function Two() {
      const [at, setAt] = useState(0);
      return (
        <>
          <button data-testid="next" onClick={() => setAt(1)} />
          <ErasureSheet
            acting={{ action: "contest", request: rows[at]! }}
            rows={rows}
            sheet={{ open: true, onOpenChange() {}, onCloseAutoFocus() {} }}
            onDone={() => {}}
          />
        </>
      );
    }
    renderSignedIn(<Two />, ["customer:read"], "agency");
    await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    await userEvent.type(reason(), "Do primeiro");
    fireEvent.click(screen.getByTestId("next"));
    expect(await screen.findByText(/apagar RG/)).toBeInTheDocument();
    expect(reason()).toHaveValue("");
  });

  it("says that a contest changes nothing when the document came after the page was read", async () => {
    open();
    const contest = await screen.findByRole("button", { name: "Contestar" });
    rows = [row("1", { can_contest: true, ...attached })];
    await userEvent.click(contest);
    const send = await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    expect(send).toHaveAccessibleDescription(/não impede que os dados sejam apagados depois de 03\/01\/2027/);
    await userEvent.type(reason(), "Ainda atendo");
    await userEvent.click(send);
    await waitFor(() => expect(sent).toEqual([{ reason: "Ainda atendo", is_attached: true }]));
  });

  it("waits for the network to say whether the document came, and sends nothing before", async () => {
    open();
    const contest = await screen.findByRole("button", { name: "Contestar" });
    rows = [row("1", { can_contest: true, ...attached })];
    onTestFinished(() => act(() => onlineManager.setOnline(true)));
    act(() => onlineManager.setOnline(false));
    await userEvent.click(contest);
    await userEvent.type(reason(), "Ainda atendo");
    const send = (await sheet()).getByRole("button", { name: "Conferindo…" });
    await userEvent.click(send);
    expect(sent).toEqual([]);
    act(() => onlineManager.setOnline(true));
    expect(await screen.findByText(/A sua contestação fica registrada/)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Enviar contestação" }));
    await waitFor(() => expect(sent).toEqual([{ reason: "Ainda atendo", is_attached: true }]));
  });

  it("can be sent when the request could not be read again", async () => {
    open();
    const contest = await screen.findByRole("button", { name: "Contestar" });
    server.use(http.get("*/api/erasure-requests", () => refuse(500, "Falhou.")));
    await userEvent.click(contest);
    await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    await userEvent.type(reason(), "Ainda atendo");
    await press("Enviar contestação");
    await waitFor(() => expect(sent).toEqual([{ reason: "Ainda atendo", is_attached: false }]));
  });

  it("says that a contest may have been sent without waiting for the network to come back", async () => {
    const { client } = open();
    await press("Contestar");
    await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    await userEvent.type(reason(), "Ainda atendo");
    loseNetworkIn(client, "*/api/erasure-requests");
    answer = () => HttpResponse.error() as Response;
    await press("Enviar contestação");
    expect(await screen.findByText(/^Não deu para confirmar se a contestação foi enviada/)).toBeInTheDocument();
    await waitFor(() => expect(onlineManager.isOnline()).toBe(false));
    expect(screen.getByRole("button", { name: "Enviar contestação" })).toBeInTheDocument();
  });

  it("keeps what was typed and asks again when the document comes at that very moment", async () => {
    answer = () => refuse(409, "O documento foi anexado.", null, "conflict");
    open();
    await press("Contestar");
    await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    await userEvent.type(reason(), "Ainda atendo");
    await press("Enviar contestação");
    const warning = await screen.findByText(/A sua contestação fica registrada/);
    await waitFor(() => expect(warning.closest("[role=status]")).toHaveFocus());
    expect(reason()).toHaveValue("Ainda atendo");
    expect(sent).toHaveLength(1);
    answer = () => new HttpResponse(null, { status: 204 });
    await press("Enviar contestação");
    await waitFor(() => expect(sent.at(-1)).toEqual({ reason: "Ainda atendo", is_attached: true }));
  });

  it("keeps the sheet and what was typed when the request ends underneath", async () => {
    answer = () => {
      rows = [];
      return refuse(409, "O prazo para contestar terminou.", null, "refused");
    };
    open();
    await press("Contestar");
    await (await sheet()).findByRole("button", { name: "Enviar contestação" });
    await userEvent.type(reason(), "Ainda atendo");
    await press("Enviar contestação");
    expect(await screen.findByText("O prazo para contestar terminou.")).toBeInTheDocument();
    expect(await screen.findByText("Este pedido não está mais aberto.")).toBeInTheDocument();
    expect(reason()).toHaveValue("Ainda atendo");
  });
});

describe("attaching", () => {
  const pdf = new File(["%PDF"], "pedido.pdf", { type: "application/pdf" });
  const late = { can_attach: true, contested_at: "2027-01-01T15:00:00Z", attach_until: "2027-01-13" };
  const choose = (file = pdf) => userEvent.upload(screen.getByLabelText("Arquivo"), file, { applyAccept: false });
  let sent: string[];
  let answer: () => Response;

  beforeEach(async () => {
    await sendFilesNatively();
    sent = [];
    answer = () => new HttpResponse(null, { status: 204 });
    server.use(
      http.post("*/api/erasure-requests/1/attachment", async ({ request }) => {
        sent.push(await request.text());
        return answer();
      }),
    );
  });

  it("asks for the file, and not for the password while the term to contest runs", async () => {
    rows = [row("1", { can_attach: true })];
    open();
    await press("Anexar pedido escrito");
    await press("Anexar");
    expect(await screen.findByText("Escolha o arquivo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /escolher arquivo/ })).toHaveFocus();
    await choose(new File(["GIF"], "foto.gif", { type: "image/gif" }));
    expect(screen.getByText("Este arquivo não é PDF, JPG, PNG ou WebP.")).toBeInTheDocument();
    await choose();
    expect(screen.getByText(/^pedido\.pdf/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar" })).toHaveAccessibleDescription(/Nada é apagado antes de 03\/01\/2027/);
    await press("Anexar");
    expect(await screen.findByText("Pedido escrito anexado.")).toBeInTheDocument();
    expect(sent[0]).not.toContain("current_password");
  });

  it("does not say that attaching erases the data while a rental lasts", async () => {
    rows = [row("1", { ...late, attach_needs_password: true, kept_by: "rental_in_force" })];
    open();
    await press("Anexar pedido escrito");
    expect(await screen.findByRole("button", { name: "Anexar" })).toHaveAccessibleDescription(
      "Uma locação em vigor guarda estes dados. Nada é apagado enquanto ela durar.",
    );
  });

  it("warns and asks for the password when attaching erases soon after", async () => {
    rows = [row("1", { ...late, attach_needs_password: true })];
    open();
    await press("Anexar pedido escrito");
    await choose();
    expect(screen.getByRole("button", { name: "Anexar" })).toHaveAccessibleDescription(
      "Ao anexar, os dados são apagados em seguida. Não dá para desfazer.",
    );
    await press("Anexar");
    expect(screen.getByLabelText("Senha atual")).toHaveFocus();
    expect(sent).toEqual([]);
    await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
    await press("Anexar");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toContain("senha inventada");
  });

  it.each([
    [409, "refused", null],
    [429, "too_many", null],
    [422, "validation", "file"],
    [500, "internal", null],
  ])("empties the password and keeps the file after a %i", async (status, code, field) => {
    rows = [row("1", { ...late, attach_needs_password: true })];
    answer = () => HttpResponse.json({ error: { code, field, message: "Não deu." } }, { status });
    open();
    await press("Anexar pedido escrito");
    await choose();
    await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
    await press("Anexar");
    await waitFor(() => expect(sent).toHaveLength(1));
    await waitFor(() => expect(screen.getByLabelText("Senha atual")).toHaveValue(""));
    expect(screen.getByText(/^pedido\.pdf/)).toBeInTheDocument();
  });

  it("asks for the password when the term ends with the sheet open, and keeps the file", async () => {
    rows = [row("1", late)];
    answer = () => refuse(422, "Digite a sua senha atual.", "current_password");
    open();
    await press("Anexar pedido escrito");
    await choose();
    await press("Anexar");
    expect(await screen.findByText("Digite a sua senha atual.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("Senha atual")).toHaveFocus());
    expect(screen.getByText(/^pedido\.pdf/)).toBeInTheDocument();
    expect(screen.getByText(/os dados são apagados em seguida/)).toBeInTheDocument();
  });
});
