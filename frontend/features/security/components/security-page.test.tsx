import { screen } from "@testing-library/react";
import { delay, http } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, renderPage } from "./test-support";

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
    renderPage();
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
    renderPage();
    expect(
      await screen.findByText("Não foi possível carregar a verificação em duas etapas."),
    ).toBeInTheDocument();
    expect(await screen.findByText("Em uso agora")).toBeInTheDocument();
    await click("Tentar novamente");
    expect(await button("Ativar")).toBeInTheDocument();
  });
});
