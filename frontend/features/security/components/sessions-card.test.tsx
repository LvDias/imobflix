import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, ok, phone, renderPage } from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

let state: ReturnType<typeof mockSecurity>["state"];

beforeEach(() => {
  const mock = mockSecurity();
  state = mock.state;
  server.use(...mock.handlers);
});
afterEach(() => {
  toast.dismiss();
  vi.mocked(replaceDocument).mockReset();
});

describe("sessions", () => {
  it("lists device, last use and the current one", async () => {
    renderPage();
    expect(await screen.findByText("Em uso agora")).toBeInTheDocument();
    expect(screen.getByText("Este aparelho")).toBeInTheDocument();
    expect(screen.getByText("Usada há menos de 1 hora")).toBeInTheDocument();
    expect(await button("Encerrar sessão: Aparelho não identificado, usada em 05/01/2026")).toBeInTheDocument();
    expect(await button("Sair")).toBeInTheDocument();
  });

  it.each([
    [() => ok(phone), "Sessão encerrada."],
    [() => fail(404, "not_found"), "Esta sessão já tinha sido encerrada."],
  ])("ends one, moving focus to the next and then to the heading", async (answer, text) => {
    server.use(
      http.delete("*/api/sessions/:id", ({ params }) => {
        state.sessions = state.sessions.filter((session) => session.id !== params.id);
        return answer();
      }),
    );
    renderPage();
    await click(/^Encerrar sessão: Safari/);
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Safari no iPhone")).not.toBeInTheDocument());
    expect(await button(/^Encerrar sessão: Aparelho/)).toHaveFocus();
    await click(/^Encerrar sessão: Aparelho/);
    expect(await screen.findByText("Nenhum outro aparelho conectado.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Sessões ativas" })).toHaveFocus();
  });

  it("keeps the row when ending it failed", async () => {
    server.use(http.delete("*/api/sessions/:id", () => fail(500)));
    renderPage();
    await click(/^Encerrar sessão: Safari/);
    expect(await screen.findByText(/^Não foi possível concluir\./)).toBeInTheDocument();
    expect(await button(/^Encerrar sessão: Safari/)).toBeInTheDocument();
  });

  it("ends all only after confirming, then leaves with the notice", async () => {
    const endAll = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(http.delete("*/api/sessions", endAll));
    renderPage();
    await click("Encerrar todas as sessões");
    expect(await button("Cancelar")).toHaveFocus();
    expect(endAll).not.toHaveBeenCalled();
    await click("Encerrar todas");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessoes-encerradas"));
    expect(endAll).toHaveBeenCalledOnce();
  });
});
