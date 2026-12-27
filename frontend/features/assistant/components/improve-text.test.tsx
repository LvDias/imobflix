import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import type { Assistant } from "../api/use-assistant";
import { ImproveText } from "./improve-text";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const typed = "  Trabalho com imoveis a dez ano\n";
const better = "Trabalho com imóveis há dez anos.";
const off: Assistant = {
  status: "off",
  text_version: 1,
  accepted: false,
  can_manage: false,
  has_conversations: false,
  enabled_at: null,
  enabled_by_name: null,
  personal_books: null,
  used_percent: null,
};

let sent: unknown[];
let answer: () => Response | Promise<Response>;

const refuse = (status: number, code: string, message = "Erro") =>
  HttpResponse.json({ error: { code, message, field: null } }, { status });

beforeEach(() => {
  sent = [];
  answer = () => HttpResponse.json({ data: { text: better } });
  const workspace = { id: "conta", role: "broker", permissions: [] };
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace } })),
    http.get("*/api/assistant", () => HttpResponse.json({ data: off })),
    http.post("*/api/assistant/text-improvements", async ({ request }) => {
      sent.push(await request.json());
      return answer();
    }),
  );
});

function Field({ start }: { start: string }) {
  const [text, setText] = useState(start);
  return (
    <>
      <textarea aria-label="Texto" value={text} onChange={(event) => setText(event.target.value)} />
      <ImproveText field="presentation" text={text} onChange={setText} />
    </>
  );
}

const show = (start = typed) =>
  render(
    <QueryClientProvider client={createQueryClient()}>
      <Field start={start} />
    </QueryClientProvider>,
  );
const field = () => screen.getByRole("textbox", { name: "Texto" });
const button = () => screen.findByRole("button", { name: "Melhorar com IA: Apresentação" });

it("improves the text with the chat turned off, and brings back exactly the one of before", async () => {
  show();
  await userEvent.click(await button());
  await waitFor(() => expect(field()).toHaveValue(better));
  expect(sent).toEqual([{ field: "presentation", text: typed }]);
  expect(screen.getByRole("status")).toHaveTextContent("Texto melhorado. Confira antes de salvar.");

  await userEvent.click(screen.getByRole("button", { name: "Desfazer: Apresentação" }));
  expect(field()).toHaveValue(typed);
  expect(screen.queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
  await waitFor(async () => expect(await button()).toHaveFocus());
});

it("brings back what the person wrote, also after improving twice", async () => {
  show();
  await userEvent.click(await button());
  await waitFor(() => expect(field()).toHaveValue(better));
  answer = () => HttpResponse.json({ data: { text: "Outra versão." } });
  await userEvent.click(await button());
  await waitFor(() => expect(field()).toHaveValue("Outra versão."));
  await userEvent.click(screen.getByRole("button", { name: "Desfazer: Apresentação" }));
  expect(field()).toHaveValue(typed);
});

it("sends once, and keeps what is typed while it waits", async () => {
  let finish = () => {};
  answer = () =>
    new Promise((resolve) => {
      finish = () => resolve(HttpResponse.json({ data: { text: better } }));
    });
  show("Texto");
  await userEvent.click(await button());
  const waiting = await screen.findByRole("button", { name: "Melhorando…: Apresentação" });
  expect(screen.getByRole("status")).toHaveTextContent("Melhorando…");
  await userEvent.click(waiting);
  await userEvent.type(field(), " novo");
  await waitFor(() => expect(sent).toHaveLength(1));
  finish();
  expect(await screen.findByText("Você mudou o texto enquanto a IA escrevia. Nada foi trocado.")).toBeInTheDocument();
  expect(field()).toHaveValue("Texto novo");
  expect(screen.queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
  expect(sent).toHaveLength(1);
});

const noAnswer = "A ajuda com IA não respondeu. Tente de novo em instantes.";
const limit = "O limite de uso da IA deste mês acabou. Ele volta em 01/01/2027.";
const refused = "A IA não respondeu a este pedido. Tente perguntar de outro jeito.";
it.each([
  [502, "external_service_error", "Erro", noAnswer],
  [404, "not_found", "Registro não encontrado.", noAnswer],
  [429, "rate_limited", "Erro", noAnswer],
  [429, "monthly_limit_reached", limit, limit],
  [409, "answer_refused", refused, refused],
])("keeps the text after %s %s, and says why", async (status, code, message, shown) => {
  answer = () => refuse(status, code, message);
  show();
  await userEvent.click(await button());
  expect(await screen.findByRole("alert")).toHaveTextContent(shown);
  expect(field()).toHaveValue(typed);
  expect(screen.queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
});

it("is off while the field is empty", async () => {
  show(" ");
  expect(await button()).toBeDisabled();
  await userEvent.type(field(), "Texto");
  expect(await button()).toBeEnabled();
});

it("shows nothing when the server has no AI for this account", async () => {
  const asked = vi.fn();
  server.use(
    http.get("*/api/assistant", () => {
      asked();
      return refuse(404, "not_found");
    }),
  );
  show();
  await waitFor(() => expect(asked).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
  expect(screen.queryByText(/Anthropic/)).not.toBeInTheDocument();
});
