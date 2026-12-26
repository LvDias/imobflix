import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { Assistant } from "../api/use-assistant";
import type { Conversation } from "../api/use-conversations";
import { AssistantEntry, AssistantProvider, ConversationsLink } from "./assistant-entry";
import { AssistantPage } from "./assistant-page";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));
vi.mock("next/navigation", () => ({ usePathname: () => "/", notFound: vi.fn() }));

const url = "*/api/assistant/conversations";
const conversation = (id: string, changes: Partial<Conversation> = {}): Conversation => ({
  id,
  status: "open",
  read_only_reason: null,
  created_at: `2026-12-${id}T17:05:00Z`,
  last_message_at: `2026-12-${id}T17:05:00Z`,
  ...changes,
});
const hidden = { status: "unavailable", created_at: null, last_message_at: null } as const;
const complete = { answer_to: null, has_outside_contact: false, is_interrupted: false, links: [] };
const messages: components["schemas"]["ConversationMessageDto"][] = [
  { ...complete, id: "1", author: "person", text: "Quem ligar hoje?", created_at: "2026-12-23T17:05:00Z" },
  {
    ...complete,
    id: "2",
    author: "assistant",
    text: "<b>Bia</b>\nhttps://exemplo.com 11912345678",
    created_at: "2026-12-23T17:05:09Z",
    answer_to: "1",
    has_outside_contact: true,
  },
];
let assistant: Assistant;
let conversations: Conversation[];
const fail = (status: number) => HttpResponse.json({ error: { code: "error", message: "Erro" } }, { status });

beforeEach(() => {
  assistant = {
    status: "off",
    text_version: 1,
    accepted: true,
    can_manage: false,
    has_conversations: true,
    enabled_at: null,
    enabled_by_name: null,
    personal_books: null,
    used_percent: null,
  };
  conversations = [conversation("23"), conversation("22", { status: "read_only", read_only_reason: "anonymized" })];
  const workspace = { id: "conta", role: "broker", permissions: [] };
  const workspaces = [{ id: "conta", name: "Conta Exemplo", kind: "agency", role: "broker" }];
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace, workspaces } })),
    http.get("*/api/assistant", () =>
      HttpResponse.json({ data: { ...assistant, has_conversations: conversations.length > 0 } }),
    ),
    http.get(url, ({ request }) => {
      const page = Number(new URL(request.url).searchParams.get("page"));
      const data = conversations.slice((page - 1) * 20, page * 20);
      return HttpResponse.json({ data, meta: { page, per_page: 20, total: conversations.length } });
    }),
    http.get(`${url}/:id`, ({ params }) => {
      const found = conversations.find(({ id }) => id === params.id);
      if (!found) return fail(404);
      return HttpResponse.json({ data: { ...found, messages: found.status === "unavailable" ? [] : messages } });
    }),
    http.delete(`${url}/:id`, ({ params }) => {
      conversations = conversations.filter(({ id }) => id !== params.id);
      return new HttpResponse(null, { status: 204 });
    }),
  );
});
afterEach(() => {
  toast.dismiss();
});

const button = (name: string) => screen.findByRole("button", { name });
const press = async (name: string) => userEvent.click(await button(name));
async function openEntry() {
  render(
    <QueryClientProvider client={createQueryClient()}>
      <AssistantProvider>
        <AssistantEntry place="bar" />
        <h1 tabIndex={-1}>Início</h1>
      </AssistantProvider>
      <Toaster />
    </QueryClientProvider>,
  );
  await press("Ajuda com IA");
}
const erase = async (name: string) => {
  await press(name);
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Apagar conversa" }));
};

it.each<[Assistant["status"], boolean, string]>([
  ["off", false, "A Ajuda com IA está desligada nesta conta. Você ainda pode ler e apagar as suas conversas."],
  ["new_text", false, "A Ajuda com IA está parada até o titular aceitar o texto novo. Você ainda pode ler e apagar as suas conversas."],
])("opens straight on the conversations while the chat is %s", async (status, can_manage, text) => {
  assistant = { ...assistant, status, can_manage, accepted: false };
  await openEntry();
  expect(await screen.findByText(text)).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Suas conversas" })).toHaveFocus());
  expect(await button("Conversa de 23/12/2026 14:05")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
  expect(screen.queryByText("Antes de começar")).not.toBeInTheDocument();
});

it("moves from the notice to the conversations when the chat stops", async () => {
  assistant = { ...assistant, status: "on", accepted: false };
  server.use(
    http.post("*/api/assistant/acceptances", () => {
      assistant = { ...assistant, status: "off" };
      return fail(409);
    }),
  );
  await openEntry();
  await press("Continuar");
  expect(await screen.findByText(/^A Ajuda com IA está desligada nesta conta\./)).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Suas conversas" })).toHaveFocus();
});

it("takes the owner from the page to their conversations, with the way to the new text", async () => {
  assistant = { ...assistant, status: "new_text", can_manage: true };
  render(
    <QueryClientProvider client={createQueryClient()}>
      <AssistantProvider>
        <AssistantPage />
      </AssistantProvider>
    </QueryClientProvider>,
  );
  await press("Ver as minhas conversas");
  expect(await screen.findByText(/^A Ajuda com IA está parada até você aceitar o texto novo\./)).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ler e aceitar" })).toHaveAttribute("href", "/configuracoes/ajuda-com-ia");
});

it("reads a conversation as plain text, says why it is closed, and goes back", async () => {
  await openEntry();
  await press("Conversa de 22/12/2026 14:05 Só leitura");
  await waitFor(() => expect(screen.getByRole("heading", { name: "Conversa de 22/12/2026 14:05" })).toHaveFocus());
  const [asked, answered] = within(screen.getByRole("dialog")).getAllByRole("listitem");
  expect(asked).toHaveTextContent("Você: Quem ligar hoje?");
  expect(answered).toHaveTextContent("Ajuda com IA: <b>Bia</b> https://exemplo.com 11912345678");
  expect(within(answered).queryByRole("link")).not.toBeInTheDocument();
  expect(screen.getByText(/^Os dados de um cliente citado aqui foram apagados\./)).toBeInTheDocument();
  await press("Voltar");
  expect(await screen.findByRole("heading", { name: "Suas conversas" })).toHaveFocus();
});

it("only lets erase what the person no longer sees", async () => {
  conversations = [conversation("23", hidden)];
  await openEntry();
  expect(await screen.findByText("Conversa indisponível")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Conversa indisponível" })).not.toBeInTheDocument();
  await erase("Apagar conversa indisponível");
  expect(await screen.findByText("Nenhuma conversa guardada")).toBeInTheDocument();
});

it("takes the messages off the screen when the conversation is lost before it opens", async () => {
  await openEntry();
  const row = await button("Conversa de 23/12/2026 14:05");
  conversations = [conversation("23", hidden)];
  await userEvent.click(row);
  expect(await screen.findByText("Esta conversa não está mais disponível.")).toHaveFocus();
  expect(screen.queryByText(/Quem ligar hoje/)).not.toBeInTheDocument();
});

it("erases one by one, and the entry leaves only after the sheet closes", async () => {
  await openEntry();
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Conversa apagada.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText("Conversa de 23/12/2026 14:05")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("heading", { name: "Suas conversas" })).toHaveFocus());
  await erase("Apagar conversa de 22/12/2026 14:05");
  expect(await screen.findByText("Nenhuma conversa guardada")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Suas conversas" })).toHaveFocus());
  await press("Fechar");
  await waitFor(() => expect(screen.queryByText("Ajuda com IA")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("heading", { name: "Início" })).toHaveFocus());
});

it("takes the erased one off the list even when the list cannot be read again", async () => {
  await openEntry();
  await button("Conversa de 23/12/2026 14:05");
  server.use(http.get(url, () => fail(500)));
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Conversa apagada.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText("Conversa de 23/12/2026 14:05")).not.toBeInTheDocument());
  expect(await button("Conversa de 22/12/2026 14:05 Só leitura")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Suas conversas" })).toHaveFocus());
});

it("counts as erased what another tab already erased", async () => {
  server.use(
    http.delete(`${url}/:id`, () => {
      conversations = [];
      return fail(404);
    }),
  );
  await openEntry();
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Conversa apagada.")).toBeInTheDocument();
  expect(await screen.findByText("Nenhuma conversa guardada")).toBeInTheDocument();
});

it("says that a conversation may have been erased, until another try has its answer", async () => {
  server.use(http.delete(`${url}/:id`, () => fail(500), { once: true }));
  await openEntry();
  await erase("Apagar conversa de 23/12/2026 14:05");
  const doubt =
    "Não deu para confirmar se a conversa de 23/12/2026 14:05 foi apagada. Confira em Ajuda com IA: se ela ainda estiver lá, apague de novo.";
  expect(await screen.findByText(doubt)).toBeInTheDocument();
  expect(await button("Conversa de 23/12/2026 14:05")).toBeInTheDocument();
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Conversa apagada.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
});

it("counts as erased one whose answer was lost and that is not there any more", async () => {
  server.use(
    http.delete(`${url}/:id`, ({ params }) => {
      conversations = conversations.filter(({ id }) => id !== params.id);
      return HttpResponse.error();
    }),
  );
  await openEntry();
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Conversa apagada.")).toBeInTheDocument();
  expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
});

it.each([
  ["the answer was lost", () => HttpResponse.error()],
  ["it is answered as not found", () => fail(404)],
])("does not say that a conversation was erased when the account has no chat any more and %s", async (_, answer) => {
  server.use(
    http.delete(`${url}/:id`, () => {
      server.use(
        http.get("*/api/assistant", () => fail(404)),
        http.get(`${url}/:id`, () => fail(404)),
      );
      return answer();
    }),
  );
  await openEntry();
  await erase("Apagar conversa de 23/12/2026 14:05");
  expect(await screen.findByText(/^(Não deu para confirmar|Não encontramos)/)).toBeInTheDocument();
  expect(screen.queryByText("Conversa apagada.")).not.toBeInTheDocument();
});

it("loads 20 at a time and moves to the first new one", async () => {
  conversations = Array.from({ length: 21 }, (_, index) => conversation(String(index + 1).padStart(2, "0")));
  await openEntry();
  await press("Carregar mais");
  await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(21));
  await waitFor(() => expect(screen.getAllByRole("listitem")[20]).toHaveFocus());
  expect(screen.queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
});

it.each([
  ["goes to the first new conversation from the sheet around the list", () => screen.getByRole("dialog"), 20],
  ["stays where the person went meanwhile", () => screen.getAllByRole("listitem")[0], 0],
])("the focus %s", async (_, place, expected) => {
  conversations = Array.from({ length: 21 }, (_, index) => conversation(String(index + 1).padStart(2, "0")));
  await openEntry();
  await button("Carregar mais");
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.use(
    http.get(url, async () => {
      await held;
      return HttpResponse.json({ data: conversations.slice(20), meta: { page: 2, per_page: 20, total: 21 } });
    }),
  );
  await press("Carregar mais");
  act(() => place().focus());
  release();
  await waitFor(() => expect(screen.getAllByRole("listitem")).toHaveLength(21));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(screen.getAllByRole("listitem")[expected]).toHaveFocus();
});

it("recovers from a list and a conversation that did not load", async () => {
  server.use(http.get(url, () => fail(422), { once: true }), http.get(`${url}/:id`, () => fail(422), { once: true }));
  await openEntry();
  expect(await screen.findByText("Não foi possível carregar as conversas.")).toBeInTheDocument();
  await press("Tentar novamente");
  await press("Conversa de 23/12/2026 14:05");
  expect(await screen.findByText("Não foi possível carregar a conversa.")).toBeInTheDocument();
  await press("Tentar novamente");
  expect(await screen.findByText(/Quem ligar hoje/)).toBeInTheDocument();
});

it("lets read and erase before going on in the text, and accepts nothing by that", async () => {
  assistant = { ...assistant, status: "on", accepted: false };
  const accepted = vi.fn(() => new HttpResponse(null, { status: 204 }));
  server.use(http.post("*/api/assistant/acceptances", accepted));
  await openEntry();
  expect(await screen.findByRole("heading", { name: "Antes de começar" })).toBeInTheDocument();
  await press("Conversas");
  const text = "Para perguntar, leia antes as informações da Ajuda com IA. Você já pode ler e apagar as suas conversas.";
  expect(await screen.findByText(text)).toBeInTheDocument();
  await press("Conversa de 23/12/2026 14:05");
  expect(await screen.findByText(/Quem ligar hoje/)).toBeInTheDocument();
  expect(screen.getByText(text)).toBeInTheDocument();
  await press("Ler as informações");
  expect(await screen.findByRole("heading", { name: "Antes de começar" })).toHaveFocus();
  await press("Conversas");
  await erase("Apagar conversa de 23/12/2026 14:05");
  await waitFor(() => expect(screen.queryByText("Conversa de 23/12/2026 14:05")).not.toBeInTheDocument());
  await erase("Apagar conversa de 22/12/2026 14:05");
  expect(await screen.findByText("Nenhuma conversa guardada")).toBeInTheDocument();
  await press("Voltar");
  expect(await screen.findByRole("heading", { name: "Antes de começar" })).toHaveFocus();
  expect(accepted).not.toHaveBeenCalled();
});

it("has no list to open before the first conversation", async () => {
  assistant = { ...assistant, status: "on", accepted: false };
  conversations = [];
  await openEntry();
  expect(await screen.findByRole("heading", { name: "Antes de começar" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Conversas" })).not.toBeInTheDocument();
});

it("has the conversations one step away while the chat is on", async () => {
  assistant = { ...assistant, status: "on" };
  await openEntry();
  await press("Conversas");
  expect(await screen.findByRole("heading", { name: "Suas conversas" })).toHaveFocus();
  await press("Voltar");
  expect(await screen.findByText("Como posso ajudar?")).toBeInTheDocument();
});

const showLink = (assistantProvider = true) => {
  const text = (
    <>
      <h1 tabIndex={-1}>Segurança</h1>
      <p>
        <ConversationsLink>Leia lá</ConversationsLink>.
      </p>
    </>
  );
  return render(
    <QueryClientProvider client={createQueryClient()}>
      {assistantProvider ? <AssistantProvider>{text}</AssistantProvider> : text}
    </QueryClientProvider>,
  );
};

it.each<Assistant["status"]>(["on", "off", "new_text"])(
  "opens the list from a text of another page while the chat is %s, and gives the focus back",
  async (status) => {
    assistant = { ...assistant, status, can_manage: true };
    showLink();
    await press("Leia lá");
    expect(await button("Conversa de 23/12/2026 14:05")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(async () => expect(await button("Leia lá")).toHaveFocus());
  },
);

it("moves to the title when the owner erases the last one opened from the text", async () => {
  assistant = { ...assistant, status: "on", can_manage: true };
  conversations = [conversation("23")];
  showLink();
  await press("Leia lá");
  await erase("Apagar conversa de 23/12/2026 14:05");
  await waitFor(() => expect(screen.queryByRole("button", { name: /^Conversa de/ })).not.toBeInTheDocument());
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("button", { name: "Leia lá" })).not.toBeInTheDocument());
  expect(screen.getByRole("heading", { name: "Segurança" })).toHaveFocus();
});

it("leaves only the text for who has no conversation to open, or no chat", async () => {
  conversations = [];
  const asked = vi.fn();
  server.events.on("response:mocked", ({ request }) => {
    if (new URL(request.url).pathname === "/api/assistant") asked();
  });
  const { unmount } = showLink();
  await waitFor(() => expect(asked).toHaveBeenCalled());
  expect(screen.getByText("Leia lá.")).toBeInTheDocument();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
  unmount();

  showLink(false);
  expect(screen.getByText("Leia lá.")).toBeInTheDocument();
  server.events.removeAllListeners();
});
