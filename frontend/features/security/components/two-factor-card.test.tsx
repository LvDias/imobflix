import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { focusManager } from "@tanstack/react-query";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, ok, renderOpenPage, type, wrongPassword } from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const recoveryCodes = Array.from({ length: 10 }, (_, index) => `a1b2-c3d4-000${index}`);
const setup = {
  secret: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
  otpauth_uri: "otpauth://totp/Imobflix:ana%40exemplo.com?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Imobflix",
};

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

describe("two-step verification", () => {
  const toKey = async () => {
    server.use(http.post("*/api/two-factor", () => ok(setup)));
    await renderOpenPage();
    await click("Ativar");
    await type("Senha atual", "senha");
    await click("Continuar");
    await screen.findByRole("heading", { name: "Etapa 2 de 4: adicione ao aplicativo" });
  };
  const toCode = async () => {
    await toKey();
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
  };

  it("asks for no key before the right password", async () => {
    const start = vi.fn(wrongPassword);
    server.use(http.post("*/api/two-factor", start));
    await renderOpenPage();
    await click("Ativar");
    expect(start).not.toHaveBeenCalled();
    await type("Senha atual", "errada");
    await click("Continuar");
    expect(await screen.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: /QR code/ })).not.toBeInTheDocument();
  });

  it("draws the QR code in the page, with the key in groups of four", async () => {
    await toKey();
    expect(screen.getByRole("heading", { name: /^Etapa 2/ })).toHaveFocus();
    const code = screen.getByRole("img", { name: "QR code para o aplicativo autenticador" });
    expect(code.tagName).toBe("svg");
    expect(code.querySelectorAll("path")).toHaveLength(2);
    expect(code.querySelector("image")).toBeNull();
    expect(screen.getByText("JBSW Y3DP EHPK 3PXP JBSW Y3DP EHPK 3PXP")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir no aplicativo" })).toHaveAttribute("href", setup.otpauth_uri);
  });

  it("shows the ten codes once, holds the page and closes only after the tick", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => ok({ recovery_codes: recoveryCodes })));
    await toCode();
    expect(await screen.findByRole("heading", { name: /^Etapa 4 de 4/ })).toHaveFocus();
    const items = within(screen.getByRole("heading", { name: /^Etapa 4/ }).closest("form") as HTMLElement);
    expect(items.getAllByRole("listitem").map((item) => item.textContent)).toEqual(recoveryCodes);
    const closing = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(closing);
    expect(closing.defaultPrevented).toBe(true);
    expect(await button("Alterar senha")).toBeDisabled();
    expect(await button("Encerrar todas as sessões")).toBeDisabled();
    expect(await button("Sair")).toBeDisabled();

    await click("Concluir");
    expect(screen.getByText("Confirme que você guardou os códigos.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Guardei os códigos em um lugar seguro." }));
    await click("Concluir");
    expect(screen.getByRole("heading", { name: "Verificação em duas etapas" })).toHaveFocus();
    expect(screen.queryByText(recoveryCodes[0])).not.toBeInTheDocument();
    expect(await screen.findByText(/Restam 10 de 10 códigos de recuperação/)).toBeInTheDocument();
    const later = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(later);
    expect(later.defaultPrevented).toBe(false);
  });

  it("copies the codes, and says so when the browser refuses", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => ok({ recovery_codes: recoveryCodes })));
    const user = userEvent.setup();
    await toCode();
    await user.click(await button("Copiar códigos"));
    expect(await button("Copiado")).toBeInTheDocument();
    expect(await navigator.clipboard.readText()).toBe(recoveryCodes.join("\n"));
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValueOnce(new Error("denied"));
    await user.click(await button("Copiado"));
    expect(await screen.findByText("Não foi possível copiar. Selecione o texto e copie.")).toBeInTheDocument();
  });

  it("explains a wrong code on the field", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(422, "code_invalid", "code")));
    await toCode();
    expect(
      await screen.findByText("Código incorreto. Confira também se o horário do celular está certo."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Código do aplicativo")).toHaveFocus();
  });

  it("warns that the codes never arrived when the answer to the last step was lost", async () => {
    server.use(
      http.post("*/api/two-factor/confirm", () => {
        state.twoFactor = { enabled: true, recovery_codes_left: 10 };
        return HttpResponse.error();
      }),
    );
    await toCode();
    expect(await screen.findByText(/os códigos de recuperação não apareceram aqui/)).toBeInTheDocument();
    expect(screen.getByText(/^Não apague o Imobflix do aplicativo autenticador: você precisa dele/)).toBeInTheDocument();
    expect(await button("Desativar")).toBeInTheDocument();
  });

  const isDown = () => server.use(http.get("*/api/two-factor", () => fail(500)));
  const isUp = () => server.use(http.get("*/api/two-factor", () => ok(state.twoFactor)));
  const unsureOn = /^Não apague o Imobflix do aplicativo autenticador: ele pode ser necessário para entrar/;
  const unsureOff = /^Não apague ainda o Imobflix do aplicativo autenticador: .* só a senha pode estar protegendo sua conta\.$/;

  it("asks for another try when the answer was lost and it reads as off", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    await toCode();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Toque de novo em Ativar verificação, com o código que o aplicativo mostra agora. A verificação ainda aparece desativada.",
    );
    // The first one was only late.
    state.twoFactor = { enabled: true, recovery_codes_left: 10 };
    server.use(http.post("*/api/two-factor/confirm", () => fail(409, "conflict")));
    await click("Ativar verificação");
    expect(await screen.findByText(/os códigos de recuperação não apareceram aqui/)).toBeInTheDocument();
  });

  it.each([500, 409])("never says that it is off when that cannot be read, after a %s", async (status) => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(status)));
    await toKey();
    isDown();
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
    expect(await screen.findByText(unsureOn)).toBeInTheDocument();
    expect(screen.queryByText(/não vale mais/)).not.toBeInTheDocument();
    // Also in the card, until it is read.
    await click("Cancelar");
    expect(await screen.findByText(unsureOn)).toBeInTheDocument();
    expect(screen.queryByText("Desativada")).not.toBeInTheDocument();
    state.twoFactor = { enabled: true, recovery_codes_left: 10 };
    isUp();
    await click("Conferir de novo");
    expect(await screen.findByText(/os códigos de recuperação não apareceram aqui/)).toBeInTheDocument();
    expect(screen.queryByText(unsureOn)).not.toBeInTheDocument();
  });

  it("warns about the codes when a new start after the doubt finds it on", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    await toCode();
    await screen.findByText(/^Toque de novo em Ativar verificação, com o código/);
    await click("Cancelar");
    await click("Ativar");
    state.twoFactor = { enabled: true, recovery_codes_left: 10 };
    server.use(http.post("*/api/two-factor", () => fail(409, "conflict")));
    await type("Senha atual", "senha");
    await click("Continuar");
    expect(await screen.findByText(/os códigos de recuperação não apareceram aqui/)).toBeInTheDocument();
  });

  // Back from the authenticator app.
  const comeBack = async () => {
    const read = vi.fn();
    server.use(
      http.get("*/api/two-factor", () => {
        read();
        return ok(state.twoFactor);
      }),
    );
    act(() => focusManager.setFocused(false));
    act(() => focusManager.setFocused(true));
    await waitFor(() => expect(read).toHaveBeenCalled());
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    focusManager.setFocused(undefined);
  };

  it("keeps what is typed to turn off, after a doubt that was already answered", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    await toKey();
    isDown();
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
    await screen.findByText(unsureOn);
    await click("Cancelar");
    state.twoFactor = { enabled: true, recovery_codes_left: 10 };
    isUp();
    await click("Conferir de novo");
    await click("Desativar");
    await type("Senha atual", "senha");
    await comeBack();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("senha");
    expect(await button("Desativar verificação")).toBeInTheDocument();
  });

  it("opens the form to turn on after a doubt about turning off that was already answered", async () => {
    state.twoFactor = { enabled: true, recovery_codes_left: 9 };
    server.use(http.post("*/api/two-factor/disable", () => fail(500)));
    await renderOpenPage();
    await turnOff();
    await screen.findByText(/A verificação ainda aparece ativada\./);
    await click("Cancelar");
    state.twoFactor = { enabled: false, recovery_codes_left: 0 };
    await comeBack();
    await click("Ativar");
    await type("Senha atual", "senha");
    await comeBack();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("senha");
    expect(await button("Continuar")).toBeInTheDocument();
  });

  it("closes the form when a reading shows that it was done meanwhile", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    await toCode();
    await screen.findByText(/^Toque de novo em Ativar verificação.*A verificação ainda aparece desativada\./);
    state.twoFactor = { enabled: true, recovery_codes_left: 10 };
    await comeBack();
    expect(await screen.findByText(/os códigos de recuperação não apareceram aqui/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Código do aplicativo")).not.toBeInTheDocument();
  });

  it("shows the codes of another try after a doubt", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    await toCode();
    await screen.findByText(/^Toque de novo em Ativar verificação, com o código/);
    server.use(http.post("*/api/two-factor/confirm", () => ok({ recovery_codes: recoveryCodes })));
    await click("Ativar verificação");
    expect(await screen.findByText(recoveryCodes[0])).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByText(recoveryCodes[0])).toBeInTheDocument();
  });

  const turnOff = async () => {
    await click("Desativar");
    await type("Senha atual", "senha");
    await type("Código do aplicativo", "123456");
    await click("Desativar verificação");
  };

  it.each([
    [500, false],
    [500, true],
    [409, false],
  ])("after a %s says that it is off only when it was read, still on: %s", async (status, isOn) => {
    state.twoFactor = { enabled: true, recovery_codes_left: 9 };
    server.use(
      http.post("*/api/two-factor/disable", () => {
        state.twoFactor = { enabled: isOn, recovery_codes_left: isOn ? 9 : 0 };
        return fail(status);
      }),
    );
    await renderOpenPage();
    await turnOff();
    if (isOn) expect(await screen.findByRole("alert")).toHaveTextContent("Tente de novo. Se usou o aplicativo, digite o código que ele mostra agora. A verificação ainda aparece ativada.");
    else expect(await screen.findByText("Desativada")).toBeInTheDocument();
  });

  it.each([500, 409])("never says how it is when it cannot be read, after a %s of turning off", async (status) => {
    state.twoFactor = { enabled: true, recovery_codes_left: 9 };
    server.use(http.post("*/api/two-factor/disable", () => fail(status)));
    await renderOpenPage();
    await button("Desativar");
    isDown();
    await turnOff();
    expect(await screen.findByText(unsureOff)).toBeInTheDocument();
    await click("Cancelar");
    expect(await screen.findByText(unsureOff)).toBeInTheDocument();
    expect(screen.queryByText("Ativada")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    isUp();
    await click("Conferir de novo");
    expect(await screen.findByText("Ativada")).toBeInTheDocument();
  });

  it("starts again when the setup is gone", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(409, "conflict")));
    await toCode();
    expect(await screen.findByText("Esta ativação não vale mais. Comece de novo.")).toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("");
  });

  it("warns when few codes are left", async () => {
    state.twoFactor = { enabled: true, recovery_codes_left: 3 };
    await renderOpenPage();
    expect(await screen.findByText(/Restam 3 de 10/)).toBeInTheDocument();
    expect(screen.getByText(/^Restam poucos códigos\./)).toBeInTheDocument();
  });

  it.each([
    [1, /Se perdeu o celular, use este último código agora para desativar: sem ele, não dá para desativar nem entrar de novo\.$/],
    [0, /Se não tem, não saia desta conta e fale com o suporte\.$/],
  ])("says what to do without the phone when %i codes are left", async (left, text) => {
    state.twoFactor = { enabled: true, recovery_codes_left: left };
    await renderOpenPage();
    const first = await screen.findByText(/^Se ainda tem o aplicativo, desative e ative de novo para gerar outros\./);
    expect(first).toHaveTextContent(text);
  });

  it.each([true, false])("after turning off lands on its title, unless a dialog is over the page: %s", async (covered) => {
    state.twoFactor = { enabled: true, recovery_codes_left: 9 };
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.post("*/api/two-factor/disable", async () => {
        await answered;
        return ok({ enabled: false, recovery_codes_left: 0 });
      }),
    );
    await renderOpenPage();
    render(
      <div role="dialog" aria-label="Ajuda com IA">
        <button type="button">Conversas</button>
      </div>,
    );
    await click("Desativar");
    await type("Senha atual", "senha");
    await type("Código do aplicativo", "123456");
    await click("Desativar verificação");
    if (covered) await click("Conversas");
    answer();
    expect(await screen.findByText("Verificação em duas etapas desativada.")).toBeInTheDocument();
    expect(await button("Ativar")).toBeInTheDocument();
    const title = screen.getByRole("heading", { name: "Verificação em duas etapas" });
    expect(covered ? await button("Conversas") : title).toHaveFocus();
  });

  it("turns off with the password and a recovery code, without saying which one was wrong", async () => {
    state.twoFactor = { enabled: true, recovery_codes_left: 9 };
    const bodies: unknown[] = [];
    server.use(
      http.post("*/api/two-factor/disable", async ({ request }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? fail(422, "validation_error", null, "Senha ou código incorretos.")
          : ok({ enabled: false, recovery_codes_left: 0 });
      }),
    );
    await renderOpenPage();
    await click("Desativar");
    await type("Senha atual", "senha");
    await type("Código do aplicativo", "123456");
    await click("Desativar verificação");
    expect(await screen.findByRole("alert")).toHaveTextContent("Senha ou código incorretos.");
    expect(screen.getByLabelText("Senha atual")).toHaveAttribute("aria-invalid", "false");
    expect(screen.getByLabelText("Código do aplicativo")).toHaveAttribute("aria-invalid", "false");

    await click("Usar um código de recuperação");
    expect(screen.getByText(/^Perdeu o celular e os códigos\?/)).toHaveTextContent("Fale com o suporte.");
    await type("Código de recuperação", "a1b2-c3d4-e5f6");
    await click("Desativar verificação");
    expect(await screen.findByText("Verificação em duas etapas desativada.")).toBeInTheDocument();
    expect(bodies.at(-1)).toEqual({ current_password: "senha", code: "a1b2-c3d4-e5f6" });
    expect(await button("Ativar")).toBeInTheDocument();
  });
});
