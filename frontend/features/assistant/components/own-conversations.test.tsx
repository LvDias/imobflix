import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import { OwnConversations } from "./own-conversations";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const url = "*/api/assistant/conversations";
const at = "2026-12-23T17:05:00Z";
const stored = { id: "conversa", status: "open", read_only_reason: null, created_at: at, last_message_at: at };

let account: string | null;
let conversations: (typeof stored)[];
let status: number;
const asked = vi.fn();
const read = vi.fn();
const erased = vi.fn();

beforeEach(() => {
  account = "conta";
  conversations = [stored];
  status = 200;
  asked.mockReset();
  read.mockReset();
  erased.mockReset();
  server.use(
    http.get("*/api/me", () => {
      const pending_terms = {
        version: "1.1",
        effective_on: "2027-01-15",
        outdated: true,
        active_workspace_id: account,
        owns_an_account: false,
      };
      return HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace: null, pending_terms } });
    }),
    http.get("*/api/assistant", () => {
      asked();
      return HttpResponse.json({ error: { code: "terms_outdated", message: "Erro" } }, { status: 403 });
    }),
    http.get(url, () => {
      read();
      if (status !== 200) return HttpResponse.json({ error: { code: "error", message: "Erro" } }, { status });
      return HttpResponse.json({ data: conversations, meta: { page: 1, per_page: 20, total: conversations.length } });
    }),
    http.get(`${url}/:id`, () =>
      HttpResponse.json({
        data: {
          ...stored,
          messages: [
            { id: "1", author: "person", text: "Quem ligar hoje?", created_at: at, answer_to: null, links: [] },
          ],
        },
      }),
    ),
    http.delete(`${url}/:id`, () => {
      erased();
      conversations = [];
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

function open() {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <OwnConversations />
    </QueryClientProvider>,
  );
  return client;
}
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

it("reads and erases the own ones, without asking for the state of the chat", async () => {
  open();
  await press("Suas conversas");
  await press("Conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Quem ligar hoje?")).toBeInTheDocument();
  await press("Voltar");
  await press("Apagar conversa de 23/12/2026 14:05");
  await userEvent.click(
    within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Apagar conversa" }),
  );
  expect(await screen.findByText("Nenhuma conversa guardada")).toBeInTheDocument();
  expect(erased).toHaveBeenCalledOnce();
  await press("Fechar");
  await waitFor(() => expect(screen.getByRole("button", { name: "Suas conversas" })).toHaveFocus());
  expect(asked).not.toHaveBeenCalled();
});

it.each([
  ["there is none", () => (conversations = [])],
  ["the account has no chat", () => (status = 404)],
])("shows nothing when %s", async (_, change) => {
  change();
  const client = open();
  await waitFor(() => expect(read).toHaveBeenCalled());
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("asks for nothing while the account was not chosen", async () => {
  account = null;
  const client = open();
  await waitFor(() => expect(client.getQueryData(["current-user"])).toBeDefined());
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(read).not.toHaveBeenCalled();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});
