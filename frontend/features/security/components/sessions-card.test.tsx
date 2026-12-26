import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, ok, phone, renderOpenPage } from "./test-support";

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
    await renderOpenPage();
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
    await renderOpenPage();
    await click(/^Encerrar sessão: Safari/);
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Safari no iPhone")).not.toBeInTheDocument());
    expect(await button(/^Encerrar sessão: Aparelho/)).toHaveFocus();
    await click(/^Encerrar sessão: Aparelho/);
    expect(await screen.findByText("Nenhum outro aparelho conectado.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Aparelhos conectados" })).toHaveFocus();
  });

  it("keeps the row when ending it failed", async () => {
    server.use(http.delete("*/api/sessions/:id", () => fail(500)));
    await renderOpenPage();
    await click(/^Encerrar sessão: Safari/);
    expect(
      await screen.findByText(
        "Não deu para confirmar se a sessão “Safari no iPhone” foi encerrada. Confira em Aparelhos conectados: se ela ainda estiver lá, encerre de novo.",
      ),
    ).toBeInTheDocument();
    expect(await button(/^Encerrar sessão: Safari/)).toBeInTheDocument();
  });

  it("counts as ended one whose answer was lost and that is not there any more", async () => {
    server.use(
      http.delete("*/api/sessions/:id", ({ params }) => {
        state.sessions = state.sessions.filter((session) => session.id !== params.id);
        return HttpResponse.error();
      }),
    );
    await renderOpenPage();
    await click(/^Encerrar sessão: Safari/);
    expect(await screen.findByText("Sessão encerrada.")).toBeInTheDocument();
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Safari no iPhone")).not.toBeInTheDocument());
  });

  it("does not say that ending all failed when there is no answer, and reads the list again", async () => {
    server.use(
      http.delete("*/api/sessions", () => {
        state.sessions = state.sessions.slice(0, 1);
        return HttpResponse.error();
      }),
    );
    await renderOpenPage();
    await click("Encerrar todas as sessões");
    await click("Encerrar todas");
    expect(
      await screen.findByText(
        "Não deu para confirmar se as sessões foram encerradas. Verifique sua conexão e confira em Aparelhos conectados: se ainda houver outras, encerre de novo.",
      ),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Safari no iPhone")).not.toBeInTheDocument());
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("ends all only after confirming, then leaves with the notice", async () => {
    const endAll = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(http.delete("*/api/sessions", endAll));
    await renderOpenPage();
    await click("Encerrar todas as sessões");
    expect(await button("Cancelar")).toHaveFocus();
    expect(endAll).not.toHaveBeenCalled();
    await click("Encerrar todas");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessoes-encerradas"));
    expect(endAll).toHaveBeenCalledOnce();
  });
});
