import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { createQueryClient } from "@/components/shared/providers";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { SecondStepPage } from "./second-step-page";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

const fail = (status: number, code = "error", field: string | null = null, headers = {}) =>
  HttpResponse.json({ error: { code, message: "Texto da API", field } }, { status, headers });
const signedIn = (left: number | null = null) => HttpResponse.json({ data: { recovery_codes_left: left } });

function mockSecondStep(answer: () => Response) {
  const bodies: unknown[] = [];
  server.use(
    http.post("*/api/sign-in/second-step", async ({ request }) => {
      bodies.push(await request.json());
      return answer();
    }),
  );
  return bodies;
}

function renderPage(returnTo = "/") {
  render(
    <QueryClientProvider client={createQueryClient()}>
      <SecondStepPage returnTo={returnTo} />
    </QueryClientProvider>,
  );
}

const appCode = () => screen.getByLabelText("Código do aplicativo");
const recoveryCode = () => screen.getByLabelText("Código de recuperação");
const confirm = () => userEvent.click(screen.getByRole("button", { name: "Confirmar" }));
const useRecoveryCode = () => userEvent.click(screen.getByRole("button", { name: "Usar um código de recuperação" }));

afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("SecondStepPage", () => {
  it("leaves no typed code in a still copy of the page", async () => {
    renderPage();
    const copied = () => freezePage().copies.flatMap((node) => [...node.querySelectorAll("input")]);
    await userEvent.type(appCode(), "123456");
    expect(copied().map(({ value }) => value)).toEqual([""]);
    await useRecoveryCode();
    await userEvent.type(recoveryCode(), "abcd-efgh");
    expect(copied().map(({ value }) => value)).toEqual([""]);
  });

  it("signs in with the app code and goes to the wanted page without a notice", async () => {
    const bodies = mockSecondStep(signedIn);
    renderPage("/clientes");
    expect(appCode()).toHaveAttribute("autocomplete", "one-time-code");
    expect(appCode()).toHaveAccessibleDescription("Digite o código de 6 dígitos do seu aplicativo autenticador.");
    await userEvent.type(appCode(), "123 456");
    expect(bodies).toEqual([]);
    await confirm();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes", undefined));
    expect(bodies).toEqual([{ code: "123456" }]);
    expect(screen.getByRole("button", { name: "Confirmando…" })).toHaveAttribute("aria-disabled", "true");
  });

  it.each([
    [9, "Você usou um código de recuperação. Restam 9."],
    [2, "Você usou um código de recuperação. Restam 2."],
    [
      1,
      {
        warning:
          "Você usou um código de recuperação. Resta 1. Se você perdeu o celular, use este último agora em Segurança para desativar a verificação: sem ele, não dá para desativar nem entrar de novo.",
      },
    ],
    [
      0,
      {
        warning:
          "Você usou seu último código de recuperação. Se ainda tem o aplicativo, desative e ative a verificação em Segurança para gerar outros. Se não tem, não saia desta conta e fale com o suporte.",
      },
    ],
  ])("signs in with a recovery code and says that %i are left", async (left, notice) => {
    const bodies = mockSecondStep(() => signedIn(left));
    renderPage();
    await useRecoveryCode();
    expect(recoveryCode()).toHaveFocus();
    expect(recoveryCode()).toHaveAccessibleDescription(
      "Digite um dos códigos que você guardou ao ativar a verificação. Cada um funciona uma vez.",
    );
    expect(recoveryCode()).toHaveAttribute("autocomplete", "off");
    expect(recoveryCode()).toHaveAttribute("autocapitalize", "none");
    expect(recoveryCode()).toHaveAttribute("spellcheck", "false");
    expect(screen.getByText(/Perdeu o celular e os códigos\?/)).toHaveTextContent("Fale com o suporte.");
    await userEvent.type(recoveryCode(), "A1B2 c3d4-e5f6");
    await confirm();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", notice));
    expect(bodies).toEqual([{ code: "A1B2 c3d4-e5f6" }]);
  });

  it("explains a refused code by its kind, and switching clears the error and the code", async () => {
    mockSecondStep(() => fail(422, "code_invalid", "code"));
    renderPage();
    await userEvent.type(appCode(), "123456");
    await confirm();
    expect(
      await screen.findByText("Código incorreto. Confira e tente de novo. Espere o próximo código do aplicativo."),
    ).toBeInTheDocument();
    expect(appCode()).toHaveFocus();
    expect(appCode()).toHaveAttribute("aria-invalid", "true");
    await userEvent.clear(appCode());
    await userEvent.type(appCode(), "222222");
    expect(appCode()).toHaveAttribute("aria-invalid", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await useRecoveryCode();
    expect(recoveryCode()).toHaveValue("");
    expect(recoveryCode()).toHaveAttribute("aria-invalid", "false");
    await userEvent.type(recoveryCode(), "a1b2-c3d4-e5f6");
    await confirm();
    expect(await screen.findByText("Código incorreto ou já usado.")).toBeInTheDocument();
    await userEvent.type(recoveryCode(), "x");
    expect(recoveryCode()).toHaveAttribute("aria-invalid", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Usar o aplicativo autenticador" }));
    expect(appCode()).toHaveFocus();
    expect(screen.queryByLabelText("Código de recuperação")).not.toBeInTheDocument();
  });

  it("ignores a second submit while the first is on its way", async () => {
    const bodies = mockSecondStep(signedIn);
    renderPage();
    await userEvent.type(appCode(), "123456{Enter}{Enter}");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(bodies).toHaveLength(1);
  });

  it("refuses an incomplete or empty code without spending an attempt", async () => {
    const bodies = mockSecondStep(signedIn);
    renderPage();
    await userEvent.type(appCode(), "123");
    await confirm();
    expect(await screen.findByText("Digite os 6 números do código.")).toBeInTheDocument();
    await useRecoveryCode();
    await userEvent.type(recoveryCode(), "  ");
    await confirm();
    expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("goes back to the password with the return page when the step has ended", async () => {
    mockSecondStep(() => fail(401));
    renderPage("/clientes");
    await userEvent.type(appCode(), "123456");
    await confirm();
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=entre-de-novo&voltar=%2Fclientes"),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    ["429", () => fail(429, "rate_limited", null, { "Retry-After": "840" }), "Muitas tentativas. Tente de novo em 14 minutos."],
    ["5xx", () => fail(500), "Não deu para confirmar se você entrou. Digite o próximo código que o aplicativo mostrar."],
    ["network failure", () => HttpResponse.error(), "Não deu para confirmar se você entrou. Verifique sua conexão e digite o próximo código que o aplicativo mostrar."],
  ])("on a %s says why and keeps the code", async (_name, answer, text) => {
    mockSecondStep(answer);
    renderPage();
    await userEvent.type(appCode(), "123456");
    await confirm();
    expect(within(await screen.findByRole("alert")).getByText(text)).toBeInTheDocument();
    expect(appCode()).toHaveValue("123456");
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("says that a recovery code may be spent when the answer was lost", async () => {
    mockSecondStep(() => fail(500));
    renderPage();
    await userEvent.click(screen.getByRole("button", { name: "Usar um código de recuperação" }));
    await userEvent.type(screen.getByLabelText("Código de recuperação"), "a1b2-c3d4-e5f6");
    await confirm();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se você entrou. Toque de novo em Confirmar; se este código for recusado, ele já foi usado: digite outro.",
    );
  });

  it("links back to the sign-in with the return page", () => {
    renderPage("/convite");
    expect(screen.getByRole("link", { name: "Voltar para o início do acesso" })).toHaveAttribute(
      "href",
      "/entrar?voltar=%2Fconvite",
    );
  });
});
