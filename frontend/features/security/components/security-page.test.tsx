import { screen } from "@testing-library/react";
import { delay, http } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, ok, renderOpenPage, renderPage, type } from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

beforeEach(() => {
  server.use(...mockSecurity().handlers);
});
afterEach(() => {
  toast.dismiss();
  vi.mocked(replaceDocument).mockReset();
});

describe("loading and errors", () => {
  it("shows a skeleton in each card", async () => {
    server.use(
      http.get("*/api/sessions", () => delay("infinite")),
      http.get("*/api/two-factor", () => delay("infinite")),
      http.get("*/api/marketing-consent", () => delay("infinite")),
    );
    await renderOpenPage();
    for (const text of [
      "Carregando sessões…",
      "Carregando verificação em duas etapas…",
      "Carregando sua escolha…",
    ]) {
      expect((await screen.findByText(text)).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
    }
  });

  it("keeps the other cards working when one fails, and recovers", async () => {
    server.use(http.get("*/api/two-factor", () => fail(500), { once: true }));
    await renderOpenPage();
    expect(
      await screen.findByText("Não foi possível carregar a verificação em duas etapas."),
    ).toBeInTheDocument();
    expect(await screen.findByText("Em uso agora")).toBeInTheDocument();
    await click("Tentar novamente");
    expect(await button("Ativar")).toBeInTheDocument();
  });
});

describe("one form at a time", () => {
  const soon = new Date(Date.now() + 60_000).toISOString();
  const others = ["Alterar celular", "Alterar senha", "Ativar", "Preparar o arquivo"];

  it("does not lose a code that was asked for, and frees the other forms on Cancelar", async () => {
    server.use(
      http.put("*/api/contact-changes/email", () =>
        ok({ address: "nova@exemplo.com", code_expires_at: soon, resend_available_at: soon }),
      ),
    );
    await renderOpenPage();
    await click("Alterar senha");
    // Nothing was asked for yet: another form takes its place.
    await click("Alterar e-mail");
    await type("Novo e-mail", "nova@exemplo.com");
    await type("Senha atual", "senha");
    await click("Enviar código");
    await screen.findByLabelText("Código do e-mail");
    await type("Código do e-mail", "123");
    for (const name of others) {
      expect(await button(name)).toHaveAccessibleDescription("Antes, confirme o código do e-mail ou cancele.");
      await click(name);
      expect(screen.getByLabelText("Código do e-mail")).toHaveValue("123");
    }
    for (const name of [/^Encerrar sessão: Safari/, "Encerrar todas as sessões"]) {
      expect(await button(name)).toBeEnabled();
    }
    await click("Cancelar");
    expect(screen.queryByText(/^Confirme ou cancele/)).not.toBeInTheDocument();
    await click("Alterar senha");
    expect(screen.getByLabelText("Nova senha")).toBeInTheDocument();
  });

  it("does not lose the key of the two steps", async () => {
    server.use(http.post("*/api/two-factor", () => ok({ secret: "ABCD", otpauth_uri: "otpauth://totp/x?secret=ABCD" })));
    await renderOpenPage();
    await click("Ativar");
    await type("Senha atual", "senha");
    await click("Continuar");
    await screen.findByRole("heading", { name: /^Etapa 2/ });
    for (const step of [/^Etapa 2/, /^Etapa 3/]) {
      await click("Alterar senha");
      expect(await button("Alterar senha")).toHaveAccessibleDescription("Antes, termine de ativar as duas etapas ou cancele.");
      expect(screen.getByRole("heading", { name: step })).toBeInTheDocument();
      if (screen.queryByRole("button", { name: "Continuar" })) await click("Continuar");
    }
  });
});

describe("ways in and out", () => {
  afterEach(() => window.history.replaceState(null, "", "/"));

  it("puts the focus on Senha when the address asks for it", async () => {
    window.history.replaceState(null, "", "/configuracoes/seguranca#senha");
    renderPage();
    expect(await screen.findByRole("heading", { name: "Senha" })).toHaveFocus();
  });

  it("without an active account goes back to the choice, never to Configurações", async () => {
    await renderOpenPage();
    expect(await screen.findByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/");
    expect(screen.queryByRole("link", { name: "Configurações" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver atividade" })).toHaveAttribute(
      "href",
      "/configuracoes/seguranca/atividade",
    );
  });
});
