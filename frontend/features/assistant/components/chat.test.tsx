import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import type { AnswerEvent } from "../api/ask";
import type { Assistant } from "../api/use-assistant";
import type { Conversation, Message } from "../api/use-conversations";
import { AssistantEntry, AssistantProvider } from "./assistant-entry";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));
vi.mock("next/navigation", () => ({ usePathname: () => "/", notFound: vi.fn() }));

const at = "2026-12-23T17:05:00Z";
const message = (id: string, author: Message["author"], text: string, more: Partial<Message> = {}): Message => ({
  id,
  author,
  text,
  created_at: at,
  answer_to: author === "assistant" ? "p1" : null,
  has_outside_contact: false,
  is_interrupted: false,
  links: [],
  ...more,
});
const stored = (more: Partial<Conversation> = {}): Conversation => ({
  id: "conversa",
  status: "open",
  read_only_reason: null,
  created_at: at,
  last_message_at: at,
  ...more,
});

let assistant: Assistant;
let conversation: Conversation | null;
let messages: Message[];
let sent: { action_id: string; question: string; conversation_id?: string }[];
let signal: AbortSignal | undefined;
let stream: ReadableStreamDefaultController<Uint8Array>;
let answer: () => Response;

const encode = (text: string) => new TextEncoder().encode(text);
const push = (...events: AnswerEvent[]) =>
  act(async () => {
    for (const event of events) stream.enqueue(encode(`${JSON.stringify(event)}\n`));
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
const end = () =>
  act(async () => {
    stream.close();
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
const refuse = (status: number, code: string, text = "Erro") =>
  HttpResponse.json({ error: { code, message: text, field: null } }, { status });
const started = (text: string): AnswerEvent => ({
  type: "started",
  conversation_id: "conversa",
  question: message("p1", "person", text),
});

beforeEach(() => {
  assistant = {
    status: "on",
    text_version: 1,
    accepted: true,
    can_manage: false,
    has_conversations: false,
    enabled_at: null,
    enabled_by_name: null,
    personal_books: null,
    used_percent: null,
  };
  conversation = stored();
  messages = [];
  sent = [];
  answer = () =>
    new HttpResponse(
      new ReadableStream<Uint8Array>({
        start(controller) {
          stream = controller;
        },
      }),
      { headers: { "Content-Type": "application/x-ndjson" } },
    );
  const workspace = { id: "conta", role: "broker", permissions: ["finance:access"] };
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace } })),
    http.get("*/api/assistant", () => HttpResponse.json({ data: assistant })),
    http.get("*/api/assistant/conversations", () =>
      HttpResponse.json({ data: conversation ? [conversation] : [], meta: { page: 1, per_page: 20, total: 1 } }),
    ),
    http.get("*/api/assistant/conversations/:id", () =>
      conversation ? HttpResponse.json({ data: { ...conversation, messages } }) : refuse(404, "not_found"),
    ),
    http.delete("*/api/assistant/conversations/:id", () => {
      conversation = null;
      return new HttpResponse(null, { status: 204 });
    }),
    http.post("*/api/assistant/messages", async ({ request }) => {
      sent.push((await request.json()) as (typeof sent)[number]);
      signal = request.signal;
      return answer();
    }),
  );
});

const field = () => screen.findByRole("textbox", { name: "Sua pergunta" });
const button = (name: string) => screen.findByRole("button", { name });
const press = async (name: string) => userEvent.click(await button(name));
const status = () => within(screen.getByRole("dialog")).getByRole("status");

async function openChat() {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <AssistantProvider>
        <AssistantEntry place="bar" />
      </AssistantProvider>
    </QueryClientProvider>,
  );
  await press("Ajuda com IA");
  await field();
  return client;
}
async function askSomething(text = "Quem ligar hoje?") {
  await userEvent.type(await field(), `${text}{Enter}`);
  await waitFor(() => expect(sent.length).toBeGreaterThan(0));
}

it("asks, says what it looks up, and puts the final answer in place of the lines", async () => {
  await openChat();
  expect(await field()).toHaveFocus();
  expect(screen.getByText(/clientes, negócios e finanças/)).toBeInTheDocument();
  await askSomething();
  expect(sent).toEqual([{ action_id: expect.any(String), question: "Quem ligar hoje?" }]);
  expect(await field()).toHaveValue("");
  expect(status()).toHaveTextContent("Pensando…");
  await push(started("Quem ligar hoje?"), { type: "lines", text: "Vou olhar.\n" });
  expect(await screen.findByText("Vou olhar.")).toBeInTheDocument();
  await push({ type: "consulting", subject: "follow_ups" });
  expect(status()).toHaveTextContent("Consultando follow-ups…");
  expect(screen.queryByText("Vou olhar.")).not.toBeInTheDocument();
  await push({ type: "lines", text: "Ligue para **Bia**.\n" });
  expect(await screen.findByText("Bia")).toBeInTheDocument();

  const final = message("r1", "assistant", "Ligue para **Caio**.", {
    has_outside_contact: true,
    links: [{ href: "/clientes/caio", label: "Caio Exemplo" }],
  });
  messages = [message("p1", "person", "Quem ligar hoje?"), final];
  await push({ type: "done", answer: final, is_stored: true });
  expect(await screen.findByText("Caio")).toBeInTheDocument();
  expect(screen.queryByText("Bia")).not.toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Caio Exemplo" })).toHaveAttribute("href", "/clientes/caio");
  expect(status()).toHaveTextContent(/^Ligue para Caio\. Este contato ou endereço veio de um arquivo/);
  expect(await field()).toHaveFocus();
  expect(screen.getAllByText(/Quem ligar hoje/)).toHaveLength(1);

  await askSomething("E amanhã?");
  await waitFor(() => expect(sent[1]).toEqual({ action_id: expect.any(String), question: "E amanhã?", conversation_id: "conversa" }));
});

it("reads an event that arrives in two pieces", async () => {
  await openChat();
  await askSomething("Olá");
  const line = `${JSON.stringify(started("Olá [CPF oculto]"))}\n`;
  const bytes = encode(line);
  await act(async () => {
    stream.enqueue(bytes.slice(0, 40));
    await new Promise((resolve) => setTimeout(resolve, 20));
    stream.enqueue(bytes.slice(40));
  });
  expect(await screen.findByText("Escondemos um número que parece CPF ou CNPJ.")).toBeInTheDocument();
});

it("asks for a text, breaks the line with Shift+Enter, and refuses what is too long", async () => {
  await openChat();
  await press("Enviar");
  expect(await screen.findByText("Escreva a sua pergunta.")).toBeInTheDocument();
  expect(await field()).toHaveFocus();
  await userEvent.keyboard("a{Shift>}{Enter}{/Shift}b");
  expect(await field()).toHaveValue("a\nb");
  await userEvent.clear(await field());
  await userEvent.click(await field());
  await userEvent.paste("a".repeat(4_001));
  await press("Enviar");
  expect(await screen.findByText("Use no máximo 4.000 caracteres.")).toBeInTheDocument();
  expect(sent).toEqual([]);
});

it("sends once on a double click, and stops only on another click", async () => {
  await openChat();
  await userEvent.type(await field(), "Oi");
  await userEvent.dblClick(await button("Enviar"));
  await push(started("Oi"), { type: "lines", text: "Uma parte.\n" });
  expect(sent).toHaveLength(1);
  const stop = await button("Parar");
  expect(stop).toHaveFocus();
  await userEvent.click(stop);
  expect(await screen.findByText("A resposta foi interrompida.")).toBeInTheDocument();
  expect(screen.getByText("Uma parte.")).toBeInTheDocument();
  expect(status()).toHaveTextContent("Resposta interrompida.");
  expect(await button("Enviar")).toHaveFocus();
  await waitFor(() => expect(signal?.aborted).toBe(true));
});

it("gives the question back when it stops before being stored, and a double click does not send it again", async () => {
  await openChat();
  await askSomething();
  await userEvent.dblClick(await button("Parar"));
  expect(await field()).toHaveValue("Quem ligar hoje?");
  await button("Enviar");
  expect(sent).toHaveLength(1);
});

it("gives the question back when another conversation starts before it is stored", async () => {
  await openChat();
  await askSomething();
  await userEvent.type(await field(), "rascunho");
  await press("Nova conversa");
  expect(await field()).toHaveValue("Quem ligar hoje?\n\nrascunho");
  await waitFor(() => expect(signal?.aborted).toBe(true));
});

it("goes to the end again when the keyboard opens, and gives the focus to the list with 'Ir para o fim'", async () => {
  const tall = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(3_000);
  const whole = window.innerHeight;
  const resize = (height: number) =>
    act(async () => {
      window.innerHeight = height;
      window.dispatchEvent(new Event("resize"));
    });
  try {
    await openChat();
    const list = screen.getByRole("region", { name: "Conversa" });
    const page = list.parentElement!;
    page.scrollTop = 0;
    await resize(400);
    expect(page.scrollTop).toBe(3_000);

    page.scrollTop = 100;
    fireEvent.scroll(page);
    await press("Ir para o fim");
    expect(page.scrollTop).toBe(3_000);
    expect(list).toHaveFocus();

    page.scrollTop = 100;
    fireEvent.scroll(page);
    await resize(420);
    expect(page.scrollTop).toBe(100);
  } finally {
    await resize(whole);
    tall.mockRestore();
  }
});

it("gives the question back when it was not sent, and tries again", async () => {
  await openChat();
  const stream = answer;
  answer = () => refuse(503, "internal");
  await askSomething();
  expect(await screen.findByText("A ajuda com IA não respondeu. Tente de novo em instantes.")).toBeInTheDocument();
  expect(await field()).toHaveValue("Quem ligar hoje?");
  expect(screen.queryByText("Você:")).not.toBeInTheDocument();
  answer = stream;
  await press("Tentar novamente");
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(sent[1]).toEqual(sent[0]);
  expect(await field()).toHaveValue("");
  expect(await field()).toHaveFocus();
});

it.each([
  ["no answer", () => HttpResponse.error(), "A resposta não chegou. Verifique sua conexão e toque em Tentar novamente: isso não conta outra pergunta."],
  ["an error of the server", () => refuse(502, "x"), "A ajuda com IA não respondeu. Tente de novo em instantes."],
])("repeats the same id after %s, until the question is known to be stored", async (_what, failed, text) => {
  await openChat();
  const stream = answer;
  answer = failed;
  await askSomething();
  expect(await screen.findByText(text)).toBeInTheDocument();
  await press("Tentar novamente");
  await waitFor(() => expect(sent).toHaveLength(2));
  await screen.findByText(text);
  // Answered before the server looks for the id: it says nothing of the first time.
  answer = () => refuse(429, "rate_limited");
  await press("Tentar novamente");
  await waitFor(() => expect(sent).toHaveLength(3));
  await button("Tentar novamente");
  answer = stream;
  // By the field, with nothing changed, it is the same question too.
  await press("Enviar");
  await waitFor(() => expect(sent).toHaveLength(4));
  expect(sent[0].action_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(new Set(sent.map(({ action_id }) => action_id)).size).toBe(1);

  await push(started("Quem ligar hoje?"));
  await end();
  expect(await screen.findByText("A resposta parou no meio. Tente de novo.")).toBeInTheDocument();
  await press("Tentar novamente");
  await waitFor(() => expect(sent).toHaveLength(5));
  expect(sent[4].action_id).not.toBe(sent[0].action_id);
});

it("shows the first answer when the question had already been answered", async () => {
  await openChat();
  const stream = answer;
  answer = () => HttpResponse.error();
  await askSomething();
  await button("Tentar novamente");
  answer = stream;
  await press("Tentar novamente");
  await waitFor(() => expect(sent).toHaveLength(2));
  await push(started("Quem ligar hoje?"), { type: "done", is_stored: true, answer: message("r1", "assistant", "Ligue para a Bia Inventada.") });
  expect(await screen.findByText("Ligue para a Bia Inventada.", { selector: "li *" })).toBeInTheDocument();
  expect(screen.getAllByText("Quem ligar hoje?")).toHaveLength(1);
  expect(await field()).toHaveValue("");
});

it("makes another id for a question that changed, and for one asked after stopping", async () => {
  await openChat();
  answer = () => HttpResponse.error();
  await askSomething();
  await button("Tentar novamente");
  await userEvent.type(await field(), " E amanhã?{Enter}");
  await waitFor(() => expect(sent).toHaveLength(2));
  await button("Tentar novamente");
  answer = () => new HttpResponse(new ReadableStream());
  await press("Tentar novamente");
  await press("Parar");
  await press("Enviar");
  await waitFor(() => expect(sent).toHaveLength(4));
  const ids = sent.map(({ action_id }) => action_id);
  expect(ids[1]).not.toBe(ids[0]);
  expect(ids[2]).toBe(ids[1]);
  expect(ids[3]).not.toBe(ids[1]);
});

it("sends to the conversations a question that arrived and has no answer yet, and does not ask it again", async () => {
  await openChat();
  const listed = vi.fn();
  answer = () => HttpResponse.error();
  await askSomething();
  await button("Tentar novamente");
  const text = "A pergunta já chegou, mas ainda não tem resposta. Veja em Conversas em alguns minutos. Se a resposta não aparecer, pergunte de novo: vai contar como outra pergunta.";
  server.use(
    http.get("*/api/assistant/conversations", () => {
      listed();
      return HttpResponse.json({ data: [stored()], meta: { page: 1, per_page: 20, total: 1 } });
    }),
  );
  answer = () => refuse(409, "answer_in_progress", text);
  await press("Tentar novamente");
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
  expect(await field()).toHaveValue("");
  expect(screen.queryByText("Quem ligar hoje?")).not.toBeInTheDocument();
  await press("Conversas");
  await waitFor(() => expect(listed).toHaveBeenCalled());
});

it.each([
  [404, "not_found"],
  [409, "conflict"],
])("gives the question back on %i %s, and asks it with another id", async (code, name) => {
  await openChat();
  answer = () => HttpResponse.error();
  await askSomething();
  await button("Tentar novamente");
  answer = () => refuse(code, name);
  await press("Tentar novamente");
  expect(await screen.findByText("A ajuda com IA não respondeu. Tente de novo em instantes.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
  expect(await field()).toHaveValue("Quem ligar hoje?");
  await press("Enviar");
  await waitFor(() => expect(sent).toHaveLength(3));
  expect(sent[1].action_id).toBe(sent[0].action_id);
  expect(sent[2].action_id).not.toBe(sent[0].action_id);
});

it("keeps the part that came when the answer is cut, and what was typed meanwhile", async () => {
  await openChat();
  await askSomething();
  await push(started("Quem ligar hoje?"), { type: "lines", text: "Só o começo.\n" });
  await userEvent.type(await field(), "outra coisa");
  await end();
  expect(await screen.findByText("A resposta parou no meio. Tente de novo.")).toBeInTheDocument();
  expect(screen.getByText("Só o começo.")).toBeInTheDocument();
  expect(await field()).toHaveValue("outra coisa");
});

it("erases the lines of an answer that was refused, and keeps the question", async () => {
  await openChat();
  await askSomething("Pedido");
  await push(started("Pedido"), { type: "lines", text: "Não devia ficar.\n" });
  const text = "A IA não respondeu a este pedido. Tente perguntar de outro jeito.";
  await push({ type: "error", code: "answer_refused", message: text });
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryByText("Não devia ficar.")).not.toBeInTheDocument();
  expect(screen.getAllByText("Pedido").length).toBeGreaterThan(0);
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
});

it.each([
  [409, "conversation_too_long", true],
  [429, "daily_limit_reached", false],
  [429, "monthly_limit_reached", false],
])("puts the reason in the place of the field on %i %s", async (code, name, offersNew) => {
  await openChat();
  answer = () => refuse(code, name, "Motivo do servidor.");
  await askSomething();
  expect(await screen.findByText("Motivo do servidor.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Enviar" })).not.toBeInTheDocument();
  expect(await field()).toHaveValue("Quem ligar hoje?");
  expect(await field()).toHaveAttribute("readonly");
  if (!offersNew) {
    expect(screen.queryByRole("button", { name: "Nova conversa" })).not.toBeInTheDocument();
    return;
  }
  await press("Nova conversa");
  await button("Enviar");
  expect(await field()).toHaveValue("Quem ligar hoje?");
  expect(await field()).toHaveFocus();
});

it("says that the chat was turned off in the middle, and keeps the part that came and the question", async () => {
  await openChat();
  await askSomething();
  await push(started("Quem ligar hoje?"), { type: "lines", text: "Só o começo.\n" });
  assistant = { ...assistant, status: "off", has_conversations: true };
  messages = [message("p1", "person", "Quem ligar hoje?")];
  await push({ type: "error", code: "conflict", message: "Erro" });
  expect(await screen.findByText(/^A Ajuda com IA está desligada nesta conta\./)).toBeInTheDocument();
  expect(screen.getByText("Só o começo.")).toBeInTheDocument();
  expect(await field()).toHaveValue("Quem ligar hoje?");
  expect(screen.queryByRole("button", { name: "Enviar" })).not.toBeInTheDocument();
});

it("goes on with a stored conversation, each answer under its own question", async () => {
  messages = [
    message("p1", "person", "Primeira"),
    message("p2", "person", "Segunda"),
    message("r2", "assistant", "Resposta dois", { answer_to: "p2" }),
    message("r1", "assistant", "Resposta um", { answer_to: "p1", is_interrupted: true }),
    message("p3", "person", "Sem resposta"),
  ];
  await openChat();
  await press("Conversas");
  await press("Conversa de 23/12/2026 14:05");
  await screen.findByText("Resposta um");
  const rows = within(screen.getByRole("region", { name: "Conversa" })).getAllByRole("listitem");
  expect(rows.map((row) => row.textContent)).toEqual([
    "Você: Primeira",
    "Ajuda com IA: Resposta umA resposta foi interrompida.",
    "Você: Segunda",
    "Ajuda com IA: Resposta dois",
    "Você: Sem resposta",
  ]);
  expect(await field()).toHaveFocus();
  await press("Conversas");
  expect(await button("Conversa de 23/12/2026 14:05 Atual")).toBeInTheDocument();
  await press("Apagar conversa de 23/12/2026 14:05");
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Apagar conversa" }));
  await screen.findByText("Nenhuma conversa ainda");
  await press("Voltar");
  expect(await screen.findByText("Como posso ajudar?")).toBeInTheDocument();
});

it("takes an answer that has just arrived off the screen, and off the screen reader, when the conversation is lost", async () => {
  const client = await openChat();
  await askSomething();
  const final = message("r1", "assistant", "Segredo.");
  messages = [message("p1", "person", "Quem ligar hoje?"), final];
  await push(started("Quem ligar hoje?"), { type: "done", answer: final, is_stored: true });
  await waitFor(() => expect(status()).toHaveTextContent("Segredo."));
  conversation = stored({ status: "unavailable", created_at: null, last_message_at: null });
  messages = [];
  await act(() => client.refetchQueries({ queryKey: ["assistant-conversation"] }));
  expect(await screen.findByText("Esta conversa não está mais disponível.")).toBeInTheDocument();
  expect(document.body).not.toHaveTextContent("Segredo");
});

it("takes the messages off the screen when the conversation is lost while open", async () => {
  messages = [message("p1", "person", "Segredo")];
  const client = await openChat();
  await press("Conversas");
  await press("Conversa de 23/12/2026 14:05");
  await screen.findByText("Segredo");
  conversation = stored({ status: "unavailable", created_at: null, last_message_at: null });
  messages = [];
  await act(() => client.refetchQueries({ queryKey: ["assistant-conversation"] }));
  expect(await screen.findByText("Esta conversa não está mais disponível.")).toBeInTheDocument();
  expect(screen.queryByText("Segredo")).not.toBeInTheDocument();
  // The one of the header, and the one in the place of the field.
  const [, inPlace] = screen.getAllByRole("button", { name: "Nova conversa" });
  await userEvent.click(inPlace);
  expect(await field()).toHaveFocus();
});

it("goes on answering with the sheet closed, and keeps what was typed", async () => {
  await openChat();
  await askSomething();
  await push(started("Quem ligar hoje?"));
  await userEvent.type(await field(), "rascunho");
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(signal?.aborted).toBe(false);
  const final = message("r1", "assistant", "Pronto.");
  messages = [message("p1", "person", "Quem ligar hoje?"), final];
  await push({ type: "done", answer: final, is_stored: true });
  await press("Ajuda com IA");
  expect(await screen.findByText("Pronto.")).toBeInTheDocument();
  expect(await field()).toHaveValue("rascunho");
});

it("says where to accept the new terms, with the question kept", async () => {
  await openChat();
  answer = () => refuse(403, "terms_outdated");
  await askSomething();
  expect((await screen.findByText("Sua pergunta não foi enviada.")).closest("[data-terms-refusal]")).toHaveFocus();
  expect(await field()).toHaveValue("Quem ligar hoje?");
});
