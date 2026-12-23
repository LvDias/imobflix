import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { ErasuresPage } from "./erasures-page";
import { list, refuse } from "./test-support";

const row = (id: string, over: Partial<ErasureRequest> = {}): ErasureRequest => ({
  id,
  status: "open",
  contact_id: "bia",
  contact_name: "Bia Inventada",
  broker_id: "caio",
  requested_by_id: "ana",
  created_at: "2026-12-29T15:00:00Z",
  contest_until: "2027-01-03",
  can_contest: false,
  can_attach: false,
  attach_needs_password: false,
  can_cancel: false,
  can_open_document: false,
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
