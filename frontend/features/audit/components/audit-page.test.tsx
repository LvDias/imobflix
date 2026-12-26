import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import type { AuditRecord } from "./format";
import { AuditPage } from "./audit-page";

const url = "*/api/audit-records";

const record: AuditRecord = {
  id: "0193e0a0-0000-7000-8000-000000000001",
  actor_id: "0193e0a0-aaaa-7000-8000-000000000002",
  channel: "web",
  action: "created",
  entity: "contact",
  entity_id: "0193e0a0-bbbb-7000-8000-000000000003",
  changes: { name: [null, "Cliente Exemplo"] },
  occurred_at: "2026-12-21T17:05:00Z",
};

function list(data: AuditRecord[], total = data.length, page = 1) {
  return HttpResponse.json({ data, meta: { page, per_page: 20, total } });
}

function renderPage(searchParams = "", onUrlUpdate?: OnUrlUpdateFunction) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
        <AuditPage />
      </NuqsTestingAdapter>
    </QueryClientProvider>,
  );
}

describe("AuditPage", () => {
  it("shows a busy skeleton while loading", async () => {
    server.use(http.get(url, async () => {
      await delay("infinite");
      return list([]);
    }));
    renderPage();
    expect(screen.getByRole("heading", { level: 1, name: "Auditoria" })).toBeInTheDocument();
    const busy = (await screen.findByText("Carregando registros…")).closest("[aria-busy]");
    expect(busy).toHaveAttribute("aria-busy", "true");
  });

  it("shows the empty state when there are no records", async () => {
    server.use(http.get(url, () => list([])));
    renderPage();
    expect(await screen.findByText("Nenhum registro ainda")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a sua atividade" })).toHaveAttribute(
      "href",
      "/configuracoes/seguranca/atividade",
    );
  });

  it("shows the out-of-range state and goes back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    server.use(http.get(url, () => list([], 25, 99)));
    renderPage("?pagina=99", onUrlUpdate);
    await userEvent.click(await screen.findByRole("button", { name: "Ir para a primeira página" }));
    expect(onUrlUpdate).toHaveBeenLastCalledWith(expect.objectContaining({ queryString: "?pagina=1" }));
  });

  it("shows a retryable error on 5xx and recovers", async () => {
    let calls = 0;
    server.use(http.get(url, () => (++calls === 1 ? new HttpResponse(null, { status: 500 }) : list([record]))));
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Não foi possível carregar")).toBeInTheDocument();
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar novamente" }));
    expect(screen.getByRole("heading", { level: 2, name: "Registros" })).toHaveFocus();
    expect((await screen.findAllByText("Cliente")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows access denied without retry on 403", async () => {
    server.use(
      http.get(url, () =>
        HttpResponse.json({ error: { code: "forbidden", message: "Sem permissão" } }, { status: 403 }),
      ),
    );
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Acesso não permitido")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a sua atividade" })).not.toBeInTheDocument();
    expect(within(alert).queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows access denied without retry on 401", async () => {
    server.use(http.get(url, () => HttpResponse.json({ error: { code: "unauthorized", message: "Entre" } }, { status: 401 })));
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Acesso não permitido")).toBeInTheDocument();
    expect(within(alert).queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows a retryable error on a network failure", async () => {
    server.use(http.get(url, () => HttpResponse.error()));
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Verifique sua conexão e tente de novo.")).toBeInTheDocument();
    expect(within(alert).getByRole("button", { name: "Tentar novamente" })).toBeInTheDocument();
  });

  it("shows Sistema for system records and no toggle when there are no changes", async () => {
    server.use(http.get(url, () => list([{ ...record, channel: "system", changes: {} }])));
    renderPage();
    const table = await screen.findByRole("table");
    expect(within(table).getAllByText("Sistema")).toHaveLength(2);
    expect(within(table).getByText("Sem detalhes")).toBeInTheDocument();
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
  });

  it("starts with the records, and keeps the ID of a card with its changes", async () => {
    server.use(http.get(url, () => list([record])));
    renderPage();
    const card = within(await screen.findByRole("listitem"));
    expect(card.queryByText(/^ID/)).not.toBeInTheDocument();
    const toggle = card.getByRole("button", { name: /^Ver alterações/ });
    const about = screen.getByRole("link", { name: "Ver a sua atividade" });
    expect(toggle.compareDocumentPosition(about)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(toggle);
    expect(card.getByText(/^ID/)).toBeInTheDocument();
  });

  it("reads a finance record that says only that a text changed, and an older one that has the text", async () => {
    const entry = { ...record, action: "updated", entity: "finance.entry" };
    const older = { description: ["Texto antigo", "Texto novo"], amount_cents: [100, 200] };
    const newer = { description: { changed: true }, amount_cents: [100, 200] };
    server.use(
      http.get(url, () =>
        list([
          { ...entry, changes: newer },
          { ...entry, id: "0193e0a0-0000-7000-8000-000000000004", changes: older },
        ]),
      ),
    );
    renderPage();
    const table = within(await screen.findByRole("table"));
    for (const toggle of table.getAllByRole("button", { name: /^Ver alterações de Alterou Lançamento/ })) {
      await userEvent.click(toggle);
    }
    const panels = table.getAllByText(/"amount_cents"/).map((panel) => JSON.parse(panel.textContent ?? ""));
    expect(panels).toEqual([newer, older]);
  });

  it("moves focus to the list heading and announces the new page", async () => {
    server.use(
      http.get(url, ({ request }) =>
        list([record], 45, Number(new URL(request.url).searchParams.get("page"))),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: /Próxima/ }));
    expect(screen.getByRole("heading", { level: 2, name: "Registros" })).toHaveFocus();
    expect(await screen.findByText("Página 2 de 3 · 45 registros")).toHaveAttribute("aria-live", "polite");
  });

  it("renders records, requests the URL page and toggles changes", async () => {
    let requested: URL | undefined;
    server.use(
      http.get(url, ({ request }) => {
        requested = new URL(request.url);
        return list([record], 45, 2);
      }),
    );
    renderPage("?pagina=2");
    const table = await screen.findByRole("table", { name: "Registros de auditoria, página 2 de 3" });
    expect(requested?.searchParams.get("page")).toBe("2");
    expect(requested?.searchParams.get("per_page")).toBe("20");
    expect(within(table).getByText("21/12/2026 14:05")).toBeInTheDocument();
    expect(within(table).getByText("Criou")).toBeInTheDocument();
    expect(screen.getByText("Página 2 de 3 · 45 registros")).toBeInTheDocument();

    const toggle = within(table).getByRole("button", { name: "Ver alterações de Criou Cliente em 21/12/2026 14:05" });
    await userEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    expect(document.getElementById(`alteracoes-${record.id}`)).toHaveTextContent("Cliente Exemplo");
  });

  it("rewrites an invalid page to the first page", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    server.use(http.get(url, () => list([])));
    renderPage("?pagina=abc", onUrlUpdate);
    await screen.findByText("Nenhum registro ainda");
    expect(onUrlUpdate).toHaveBeenCalledWith(expect.objectContaining({ queryString: "", options: expect.objectContaining({ history: "replace" }) }));
  });

  it("removes the rows already on screen when access is refused", async () => {
    server.use(
      http.get(url, ({ request }) =>
        new URL(request.url).searchParams.get("page") === "1"
          ? list([record], 45)
          : HttpResponse.json({ error: { code: "forbidden", message: "Sem permissão" } }, { status: 403 }),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: /Próxima/ }));
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("keeps the previous rows when the next page fails", async () => {
    server.use(
      http.get(url, ({ request }) =>
        new URL(request.url).searchParams.get("page") === "1"
          ? list([record], 45)
          : new HttpResponse(null, { status: 500 }),
      ),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: /Próxima/ }));
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(screen.getByRole("table")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Anterior/ })).toBeEnabled();
  });
});
