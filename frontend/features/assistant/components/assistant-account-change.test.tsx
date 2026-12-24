import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";

vi.mock("next/navigation", () => ({ usePathname: () => "/", notFound: vi.fn() }));

const accounts = [
  { id: "conta-a", name: "Conta A", kind: "agency", role: "owner" },
  { id: "conta-b", name: "Conta B", kind: "agency", role: "owner" },
];
const at = "2026-12-23T17:05:00Z";
const conversation = { id: "conversa", status: "open", read_only_reason: null, created_at: at, last_message_at: at };
let active: string;
let status: "off" | "on";
let sent: string[];

beforeEach(() => {
  // The account of the page is kept by the module that sends the requests.
  vi.resetModules();
  active = "conta-a";
  sent = [];
  const write = ({ request }: { request: Request }) => {
    sent.push(request.method);
    return new HttpResponse(null, { status: 500 });
  };
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: { id: "ana", name: "Ana Exemplo", workspace: { id: active, role: "owner", permissions: [] }, workspaces: accounts },
      }),
    ),
    http.get("*/api/assistant", () =>
      HttpResponse.json({ data: { status, text_version: 1, accepted: false, can_manage: true, has_conversations: true } }),
    ),
    http.get("*/api/assistant/conversations", () =>
      HttpResponse.json({ data: [conversation], meta: { page: 1, per_page: 20, total: 1 } }),
    ),
    http.get("*/api/assistant/conversations/:id", () =>
      HttpResponse.json({
        data: { ...conversation, messages: [{ id: "1", author: "person", text: "Quem ligar hoje?", created_at: at }] },
      }),
    ),
    http.put("*/api/assistant", write),
    http.post("*/api/assistant/acceptances", write),
  );
});

async function openPage() {
  const { PersonWatch } = await import("@/components/shared/person-watch");
  const { AssistantEntry, AssistantProvider } = await import("./assistant-entry");
  const { AssistantPage } = await import("./assistant-page");
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <PersonWatch>
        <AssistantProvider>
          <AssistantEntry place="bar" />
          <AssistantPage />
        </AssistantProvider>
      </PersonWatch>
    </QueryClientProvider>,
  );
}

async function switchInAnotherTab() {
  active = "conta-b";
  const otherTab = new BroadcastChannel("session");
  otherTab.postMessage("account");
  await screen.findByText(/^A conta ativa mudou em outra aba\./);
  otherTab.close();
  return document.querySelector<HTMLElement>("[data-account-changed]")!;
}

it("does not turn the chat on for the account chosen in another tab", async () => {
  status = "off";
  await openPage();
  await userEvent.click(await screen.findByRole("checkbox", { name: "Li e aceito, em nome da conta Conta A." }));
  const stopped = await switchInAnotherTab();
  const button = within(stopped).getByText("Ligar para a conta");
  button.click();
  button.closest("form")?.requestSubmit();
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(sent).toEqual([]);
});

it("does not record the notice of a person for the account chosen in another tab", async () => {
  status = "on";
  await openPage();
  await userEvent.click(await screen.findByRole("button", { name: "Ajuda com IA" }));
  const before = await screen.findByText("Continuar");
  const stopped = await switchInAnotherTab();
  expect(within(stopped).queryByText("Continuar")).not.toBeInTheDocument();
  before.click();
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(sent).toEqual([]);
});

it("leaves no message of a conversation on the page that stopped", async () => {
  status = "off";
  await openPage();
  await userEvent.click(await screen.findByRole("button", { name: "Ver as minhas conversas" }));
  await userEvent.click(await screen.findByRole("button", { name: "Conversa de 23/12/2026 14:05" }));
  expect(await screen.findByText(/Quem ligar hoje/)).toBeInTheDocument();
  await switchInAnotherTab();
  expect(document.body).not.toHaveTextContent("Quem ligar hoje");
});

async function openStoredConversation() {
  status = "on";
  server.use(
    http.get("*/api/assistant", () =>
      HttpResponse.json({ data: { status, text_version: 1, accepted: true, can_manage: false, has_conversations: true } }),
    ),
  );
  await openPage();
  await userEvent.click((await screen.findAllByRole("button", { name: "Ajuda com IA" }))[0]);
  await userEvent.click(await screen.findByRole("button", { name: "Conversas" }));
  await userEvent.click(await screen.findByRole("button", { name: "Conversa de 23/12/2026 14:05" }));
  expect(await screen.findByText(/Quem ligar hoje/)).toBeInTheDocument();
  return screen.getByRole("textbox", { name: "Sua pergunta" });
}

it("keeps the question being typed on the page that stopped, and never the messages", async () => {
  await userEvent.type(await openStoredConversation(), "minha pergunta");
  const stopped = await switchInAnotherTab();
  expect(document.body).not.toHaveTextContent("Quem ligar hoje");
  expect(stopped.querySelector("textarea")).toHaveValue("minha pergunta");
});

it("keeps the question just sent when the account had already changed, and sends it to nobody", async () => {
  server.use(
    http.post("*/api/assistant/messages", () => {
      sent.push("POST");
      return new HttpResponse(null, { status: 500 });
    }),
  );
  const field = await openStoredConversation();
  active = "conta-b";
  await userEvent.type(field, "minha pergunta{Enter}");
  await screen.findByText(/^A conta ativa mudou em outra aba\./);
  const stopped = document.querySelector<HTMLElement>("[data-account-changed]")!;
  expect(stopped).toHaveTextContent("minha pergunta");
  expect(document.body).not.toHaveTextContent("Quem ligar hoje");
  expect(document.body).not.toHaveTextContent("Pensando");
  expect(sent).toEqual([]);
});

it("keeps the question when a limit took the place of the field", async () => {
  server.use(
    http.post("*/api/assistant/messages", () =>
      HttpResponse.json({ error: { code: "daily_limit_reached", message: "Limite.", field: null } }, { status: 429 }),
    ),
  );
  await userEvent.type(await openStoredConversation(), "minha pergunta{Enter}");
  await screen.findByText("Limite.");
  const stopped = await switchInAnotherTab();
  expect(stopped.querySelector("textarea")).toHaveValue("minha pergunta");
  expect(document.body).not.toHaveTextContent("Quem ligar hoje");
});
