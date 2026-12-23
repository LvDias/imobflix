import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import type { SecurityEvent } from "../api/use-security-events";
import { ActivityPage } from "./activity-page";
import { eventTexts } from "./event-texts";
import { fail } from "./test-support";

const url = "*/api/me/security-events";
const event = (index: number, changes: Partial<SecurityEvent> = {}): SecurityEvent => ({
  id: `event-${index}`,
  event: "session_started",
  channel: "web",
  occurred_at: "2026-12-23T17:05:00Z",
  is_current_session: false,
  ...changes,
});
const list = (data: SecurityEvent[], total = data.length) =>
  HttpResponse.json({ data, meta: { page: 1, per_page: 20, total } });

function renderPage(searchParams = "", onUrlUpdate?: OnUrlUpdateFunction) {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
        <ActivityPage />
      </NuqsTestingAdapter>
    </QueryClientProvider>,
  );
}
const rows = async () => within(await screen.findByRole("region", { name: "Atividades" })).findAllByRole("listitem");

it("says what each event is, and marks only the current session", async () => {
  const kinds = Object.keys(eventTexts) as SecurityEvent["event"][];
  server.use(http.get(url, () => list(kinds.map((kind, index) => event(index, { event: kind, is_current_session: index === 0 })))));
  renderPage();
  const shown = await rows();
  kinds.forEach((kind, index) => {
    expect(shown[index]).toHaveTextContent(eventTexts[kind].title);
    expect(shown[index]).not.toHaveTextContent(kind);
  });
  expect(shown[0]).toHaveTextContent("23/12/2026 14:05");
  expect(shown[0]).toHaveTextContent("Nesta sessão");
  expect(screen.getAllByText("Nesta sessão")).toHaveLength(1);
});

it("never shows the code of an event it does not know", async () => {
  server.use(http.get(url, () => list([event(1, { event: "brand_new" as SecurityEvent["event"] })])));
  renderPage();
  expect((await rows())[0]).toHaveTextContent("Outra atividade de segurança");
  expect(screen.queryByText(/brand_new/)).not.toBeInTheDocument();
});

it("tells what to do before the list, also while it is empty", async () => {
  server.use(http.get(url, () => list([])));
  renderPage();
  expect(screen.getByRole("link", { name: "Alterar senha" })).toHaveAttribute("href", "/configuracoes/seguranca#senha");
  expect(await screen.findByText("Nenhuma atividade ainda")).toBeInTheDocument();
  expect(screen.getByText("O que aconteceu antes de este registro existir não aparece aqui.")).toBeInTheDocument();
});

it("changes the page with the focus on the list, and tries again after a failure", async () => {
  let broken = true;
  const asked: (string | null)[] = [];
  server.use(
    http.get(url, ({ request }) => {
      const page = new URL(request.url).searchParams.get("page");
      asked.push(page);
      return page === "2" && broken ? fail(500) : list([event(Number(page))], 21);
    }),
  );
  renderPage();
  await userEvent.click(await screen.findByRole("button", { name: "Próxima" }));
  expect(screen.getByRole("heading", { name: "Atividades" })).toHaveFocus();
  expect(await screen.findByText("Não foi possível carregar sua atividade.")).toBeInTheDocument();
  expect(await rows()).toHaveLength(1);
  broken = false;
  await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
  await waitFor(() => expect(screen.queryByText("Não foi possível carregar sua atividade.")).not.toBeInTheDocument());
  expect(asked).toEqual(["1", "2", "2"]);
});

it("drops an invalid page from the address", async () => {
  const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
  server.use(http.get(url, () => list([event(1)])));
  renderPage("?pagina=zero", onUrlUpdate);
  expect(await rows()).toHaveLength(1);
  await waitFor(() => expect(onUrlUpdate).toHaveBeenCalled());
  expect(onUrlUpdate.mock.calls[0][0].searchParams.has("pagina")).toBe(false);
  expect(onUrlUpdate.mock.calls[0][0].options.history).toBe("replace");
});

it("offers page 1 past the end", async () => {
  server.use(http.get(url, ({ request }) => list(new URL(request.url).searchParams.get("page") === "1" ? [event(1)] : [], 1)));
  renderPage("?pagina=9");
  await userEvent.click(await screen.findByRole("button", { name: "Ir para a primeira página" }));
  expect(await rows()).toHaveLength(1);
});
