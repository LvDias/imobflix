import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { ana, button, click, fail, mockSecurity, ok, renderOpenPage, type, wrongPassword } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const uri = "*/api/me/data-copy";
const notReady = "Não foi possível preparar o arquivo. Tente de novo.";
const didNotArrive =
  "O arquivo não chegou. Tente de novo. Esta tentativa pode contar no limite de 3 por dia.";
const zip = () => new HttpResponse("PK", { headers: { "Content-Type": "application/zip" } });

let state: ReturnType<typeof mockSecurity>["state"];
let saved: { name: string; blob: Blob }[];

beforeEach(() => {
  const mock = mockSecurity();
  state = mock.state;
  server.use(...mock.handlers);
  saved = [];
  let blob: Blob;
  vi.stubGlobal(
    "URL",
    Object.assign(URL, {
      createObjectURL: vi.fn((file: Blob) => {
        blob = file;
        return "blob:copy";
      }),
      revokeObjectURL: vi.fn(),
    }),
  );
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    saved.push({ name: this.download, blob });
  });
});
afterEach(() => {
  toast.dismiss();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const signedInAs = (role: string) =>
  server.use(http.get("*/api/me", () => ok({ ...ana, workspace: { id: "w1", role, permissions: [] } })));

async function open() {
  await renderOpenPage();
  await click("Preparar o arquivo");
  await screen.findByLabelText("Senha atual");
}

async function ask(password = "senha") {
  await type("Senha atual", password);
  await click("Baixar arquivo");
}

it("asks for the password, saves the file and gives the focus back", async () => {
  const sent = vi.fn();
  server.use(
    http.post(uri, async ({ request }) => {
      sent(await request.json());
      return zip();
    }),
  );
  await open();
  expect(screen.getByLabelText("Senha atual")).toHaveFocus();
  expect(screen.queryByLabelText("Código do aplicativo")).not.toBeInTheDocument();
  await click("Baixar arquivo");
  expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
  expect(sent).not.toHaveBeenCalled();

  await ask();

  expect(await screen.findByText("Arquivo baixado. Avisamos no seu e-mail.")).toBeInTheDocument();
  expect(sent).toHaveBeenCalledExactlyOnceWith({ current_password: "senha", code: "" });
  expect(saved.map(({ name }) => name)).toEqual(["meus-dados-imobflix.zip"]);
  expect(saved[0].blob.size).toBe(2);
  expect(await button("Preparar o arquivo")).toHaveFocus();
  expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
});

it("with two steps on also asks for the code, of the application or of recovery", async () => {
  state.twoFactor = { enabled: true, recovery_codes_left: 9 };
  const sent = vi.fn();
  server.use(
    http.post(uri, async ({ request }) => {
      sent(await request.json());
      return fail(422, "validation_error", null, "Senha ou código incorretos.");
    }),
  );
  await open();
  await type("Código do aplicativo", "123 456");
  await ask();
  expect(await screen.findByText("Senha ou código incorretos.")).toBeInTheDocument();
  expect(sent).toHaveBeenLastCalledWith({ current_password: "senha", code: "123456" });

  await click("Usar um código de recuperação");
  await type("Código de recuperação", "a1b2-c3d4-e5f6");
  await click("Baixar arquivo");
  await waitFor(() => expect(sent).toHaveBeenLastCalledWith({ current_password: "senha", code: "a1b2-c3d4-e5f6" }));
  expect(saved).toEqual([]);
});

const cutInTheMiddle = () =>
  new HttpResponse(
    new ReadableStream({
      start(controller) {
        controller.enqueue(new TextEncoder().encode("PK"));
        controller.error(new TypeError("network error"));
      },
    }),
    { headers: { "Content-Type": "application/zip" } },
  );
const limit = "Você já baixou os seus dados hoje o número máximo de vezes. Tente de novo amanhã.";
const busy = "Há muitos downloads agora. Tente de novo em alguns minutos.";
it.each([
  ["a wrong password", wrongPassword, "Senha incorreta."],
  ["the fourth of the day", () => fail(429, "data_copy_limit", null, limit, 3600), limit],
  ["too many copies open", () => fail(429, "data_copy_busy", null, busy, 60), busy],
  ["a server failure", () => fail(500), notReady],
  ["storage out of reach", () => fail(502, "external_service_error"), notReady],
  ["no connection", () => HttpResponse.error(), didNotArrive],
  ["a download cut in the middle", cutInTheMiddle, didNotArrive],
])("says what happened after %s and keeps the form", async (_, answer, text) => {
  server.use(http.post(uri, answer));
  await open();
  await ask();
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.getByLabelText("Senha atual")).toHaveValue("senha");
  expect(saved).toEqual([]);
});

it("says what the file has and leaves out to who enters the form with a screen reader", async () => {
  await open();
  expect(screen.getByRole("form", { name: "Baixar meus dados" })).toHaveAccessibleDescription(
    /^Não inclui clientes, negócios e finanças\..* O arquivo tem CPF, dados bancários e Pix\. Guarde em um lugar seguro\.$/,
  );
});

it.each([
  ["with properties", { workspace: { id: "w1", role: "owner", permissions: [] }, properties_enabled: true }, "clientes, negócios, imóveis e finanças"],
  ["without them", { workspace: { id: "w1", role: "owner", permissions: [] } }, "clientes, negócios e finanças"],
  [
    "before the new terms are accepted, when it cannot tell",
    { workspace: null, pending_terms: { version: 2, outdated: true, active_workspace_id: "w1" } },
    "clientes, negócios, imóveis e finanças",
  ],
])("says that the properties stay out too: %s", async (_, me, leftOut) => {
  server.use(http.get("*/api/me", () => ok({ ...ana, ...me })));
  await open();
  await waitFor(() => expect(paragraph(`^Não inclui ${leftOut}\\.`)).toBeInTheDocument());
});

it("in the day of wait shows when it ends in place of the form", async () => {
  server.use(http.get(uri, () => ok({ available_at: "2026-12-25T17:05:00Z" })));
  await renderOpenPage();
  await click("Preparar o arquivo");
  expect(await screen.findByText("Disponível a partir de 25/12/2026 14:05.")).toBeInTheDocument();
  expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
  await click("Fechar");
  expect(await button("Preparar o arquivo")).toHaveFocus();
});

it("shows the wait when it starts with the form open", async () => {
  await open();
  server.use(
    http.get(uri, () => ok({ available_at: "2026-12-25T17:05:00Z" })),
    http.post(uri, () => fail(429, "data_copy_on_hold", null, "Disponível a partir de…", 3600)),
  );
  await ask();
  expect(await screen.findByText("Disponível a partir de 25/12/2026 14:05.")).toBeInTheDocument();
  expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
});

it("offers to try again when it cannot tell whether there is a wait", async () => {
  server.use(http.get(uri, () => fail(500)));
  await renderOpenPage();
  await click("Preparar o arquivo");
  expect(await screen.findByText("Não foi possível abrir o pedido do arquivo.")).toBeInTheDocument();
  server.use(http.get(uri, () => ok({ available_at: null })));
  await click("Tentar novamente");
  expect(await screen.findByLabelText("Senha atual")).toBeInTheDocument();
});

const wholeAccount = /Para uma cópia da conta inteira, fale com o suporte\./;
const conversations = "As conversas da Ajuda com IA não vão, porque têm dados de clientes. Leia lá.";
const paragraph = (text: RegExp | string) =>
  screen.queryByText((_, element) => element?.tagName === "P" && new RegExp(text).test(element.textContent ?? ""));

it("tells the owner about the whole account, and who has conversations that they stay out", async () => {
  signedInAs("owner");
  server.use(
    http.get("*/api/assistant/conversations", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 3 } }),
    ),
  );
  await open();
  expect(paragraph(wholeAccount)).toBeInTheDocument();
  await waitFor(() => expect(paragraph(conversations)).toBeInTheDocument());
});

it.each(["admin", "broker", "finance", "assistant"])("leaves both lines out for %s without the chat", async (role) => {
  signedInAs(role);
  const asked = vi.fn(() => fail(404));
  server.use(http.get("*/api/assistant/conversations", asked));
  await open();
  await waitFor(() => expect(asked).toHaveBeenCalled());
  expect(paragraph(/^Não inclui clientes, negócios e finanças\./)).toBeInTheDocument();
  expect(paragraph(wholeAccount)).not.toBeInTheDocument();
  expect(paragraph(/^As conversas/)).not.toBeInTheDocument();
});

it.each([
  ["without the account, before accepting the new terms", null, true, 1],
  ["with the account already read", { id: "w1", role: "broker", permissions: [] }, true, 0],
  ["without an account and with the terms accepted", null, false, 0],
])("says that the conversations stay out %s: only when it cannot tell", async (_, workspace, outdated, times) => {
  const pending_terms = outdated ? { version: 2, outdated, active_workspace_id: "w1" } : null;
  const me = vi.fn(() => ok({ ...ana, workspace, pending_terms }));
  server.use(
    http.get("*/api/me", me),
    http.get("*/api/assistant/conversations", () => fail(404)),
  );
  await open();
  await waitFor(() => expect(me).toHaveReturned());
  await waitFor(() =>
    expect(screen.queryAllByText("Se você usa a Ajuda com IA, as conversas não vão neste arquivo.")).toHaveLength(times),
  );
  expect(screen.queryByText("Leia lá")).not.toBeInTheDocument();
  expect(paragraph(/cliente, aceite a versão nova dos Termos e use Exportar dados na ficha dele\.$/) !== null).toBe(outdated);
});
