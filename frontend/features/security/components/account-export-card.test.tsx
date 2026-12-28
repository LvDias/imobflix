import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { ana, click, fail, mockSecurity, ok, renderPage, type, wrongPassword } from "./test-support";

const uri = "*/api/account-export";
const title = "Baixar clientes e negócios";
const ready = { status: "ready", expires_at: "2026-12-25T17:05:00Z" };
const preparing = { status: "preparing", expires_at: null };

let state: ReturnType<typeof mockSecurity>["state"];

beforeEach(() => {
  const mock = mockSecurity();
  state = mock.state;
  server.use(...mock.handlers);
});
afterEach(() => {
  toast.dismiss();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const answers = (file: unknown, available_at: string | null = null) =>
  server.use(
    http.get("*/api/me", () => ok({ ...ana, account_export_enabled: true })),
    http.get(uri, () => ok({ available_at, file })),
  );

async function open() {
  renderPage();
  const row = await screen.findByRole("region", { name: title });
  await userEvent.click(within(row).getByRole("button", { name: new RegExp(title) }));
}

it("is not on the page, nor asked for, while it is off", async () => {
  const asked = vi.fn(() => ok({ available_at: null, file: null }));
  server.use(http.get(uri, asked));
  renderPage();
  expect(await screen.findByRole("region", { name: "Baixar meus dados" })).toBeInTheDocument();
  expect(screen.queryByText(title)).not.toBeInTheDocument();
  expect(asked).not.toHaveBeenCalled();
});

it("says what is left out, asks for the password and says that it is being prepared", async () => {
  answers(null);
  const sent = vi.fn();
  server.use(
    http.post(uri, async ({ request }) => {
      sent(await request.json());
      return HttpResponse.json({ data: { available_at: null, file: preparing } }, { status: 202 });
    }),
  );
  await open();
  await click("Pedir o arquivo");
  expect(await screen.findByRole("form", { name: "Pedir o arquivo" })).toHaveAccessibleDescription(
    /^Não inclui imóveis, finanças, arquivos, fotos, .* CPF, CNPJ e RG vão com só os 2 últimos caracteres\./,
  );
  await type("Senha atual", "senha");
  await click("Pedir o arquivo");

  expect(await screen.findByText(/^Estamos preparando o arquivo\./)).toBeInTheDocument();
  expect(sent).toHaveBeenCalledExactlyOnceWith({ current_password: "senha", code: "" });
  expect(screen.queryByRole("button", { name: /^Pedir/ })).not.toBeInTheDocument();
  expect(screen.getByRole("heading", { name: title })).toHaveFocus();
});

it("with two steps on, opens the file only with the password and a code", async () => {
  state.twoFactor = { enabled: true, recovery_codes_left: 9 };
  answers(ready);
  const names: string[] = [];
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:account"), revokeObjectURL: vi.fn() }));
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    names.push(this.download);
  });
  const sent = vi.fn();
  server.use(
    http.post("*/api/account-export/download", async ({ request }) => {
      sent(await request.json());
      return new HttpResponse("PK", { headers: { "Content-Type": "application/zip" } });
    }),
  );
  await open();
  expect(await screen.findByText("Pronto. Disponível até 25/12/2026 14:05.")).toBeInTheDocument();
  await click("Baixar o arquivo");
  await type("Senha atual", "senha");
  await type("Código do aplicativo", "123456");
  await click("Baixar o arquivo");

  await waitFor(() => expect(names).toEqual(["clientes-e-negocios-imobflix.zip"]));
  expect(sent).toHaveBeenCalledExactlyOnceWith({ current_password: "senha", code: "123456" });
});

it("says that the code is wrong, and keeps the form", async () => {
  state.twoFactor = { enabled: true, recovery_codes_left: 9 };
  answers(ready);
  const wrong = "Código incorreto. Confira e tente de novo.";
  server.use(http.post("*/api/account-export/download", () => fail(422, "code_invalid", "code", wrong)));
  await open();
  await click("Baixar o arquivo");
  await type("Senha atual", "senha");
  await type("Código do aplicativo", "123456");
  await click("Baixar o arquivo");
  expect(await screen.findByText(wrong)).toBeInTheDocument();
  expect(screen.getByLabelText("Senha atual")).toHaveValue("senha");
});

const limit = "Esta conta já pediu 2 arquivos hoje. Tente de novo amanhã.";
const already = "Já estamos preparando um arquivo de clientes e negócios.";
it.each([
  ["a wrong password", wrongPassword, "Senha incorreta."],
  ["the third of the day", () => fail(429, "account_export_limit", null, limit, 3600), limit],
  ["one already being prepared", () => fail(409, "refused", null, already), already],
  ["no connection", () => HttpResponse.error(), /^Não deu para confirmar se o pedido foi feito\./],
])("says what happened after %s and keeps the form", async (_, answer, text) => {
  answers(null);
  server.use(http.post(uri, answer));
  await open();
  await click("Pedir o arquivo");
  await type("Senha atual", "senha");
  await click("Pedir o arquivo");
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.getByLabelText("Senha atual")).toHaveValue("senha");
});

it.each([
  ["failed", "Não foi possível preparar o arquivo. Peça outro.", true],
  ["gone", "Este arquivo não existe mais. Peça outro.", true],
  ["too_large", /^Seus clientes e negócios não cabem em um arquivo só\./, false],
])("after %s says so, and offers another only when it helps", async (status, text, offers) => {
  answers({ status, expires_at: null });
  await open();
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryAllByRole("button", { name: "Pedir outro" })).toHaveLength(offers ? 1 : 0);
  expect(screen.queryByRole("button", { name: "Baixar o arquivo" })).not.toBeInTheDocument();
});

it("in the day of wait shows when it ends in place of the buttons", async () => {
  answers(ready, "2026-12-26T17:05:00Z");
  await open();
  expect(await screen.findByText("Disponível a partir de 26/12/2026 14:05.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /o arquivo$/ })).not.toBeInTheDocument();
});
