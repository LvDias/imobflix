import { focusManager, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { Activity } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { SecurityPage } from "./security-page";
import {
  ana,
  button,
  click,
  fail,
  mockSecurity,
  ok,
  openRow,
  phone,
  renderPage,
  rowButton,
  rowTitles,
  testClient,
  type,
  type RowTitle,
} from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const recoveryCodes = Array.from({ length: 10 }, (_, index) => `a1b2-c3d4-000${index}`);
const later = new Date(Date.now() + 60_000).toISOString();
const twoSteps: RowTitle = "Verificação em duas etapas";
const devices: RowTitle = "Aparelhos conectados";

let state: ReturnType<typeof mockSecurity>["state"];

beforeEach(() => {
  const mock = mockSecurity();
  state = mock.state;
  server.use(
    ...mock.handlers,
    http.post("*/api/two-factor", () => ok({ secret: "ABCD", otpauth_uri: "otpauth://totp/x?secret=ABCD" })),
    http.post("*/api/two-factor/confirm", () => {
      state.twoFactor = { enabled: true, recovery_codes_left: 10 };
      return ok({ recovery_codes: recoveryCodes });
    }),
    http.put("*/api/contact-changes/:channel", ({ params }) =>
      ok({
        address: params.channel === "email" ? "nova@exemplo.com" : "+5511988887777",
        code_expires_at: later,
        resend_available_at: later,
      }),
    ),
    http.post("*/api/contact-changes/email/confirm", () => ok({ email: "nova@exemplo.com", phone: ana.phone })),
  );
});
afterEach(() => {
  toast.dismiss();
  vi.mocked(replaceDocument).mockReset();
  window.history.replaceState(null, "", "/");
});

// jsdom has no file to save the codes to.
vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:codes");
vi.spyOn(HTMLAnchorElement.prototype, "click").mockReturnValue();

const press = async (title: RowTitle) => userEvent.click(await rowButton(title));
const says = async (title: RowTitle, text: string) =>
  waitFor(async () => expect(await rowButton(title)).toHaveAccessibleName(`${title} ${text}`.trim()));

// Every touch that a person can make on the rows: the line, its button by the keyboard, and the title that code may focus.
// Looks after each one: the next would open again what the last had closed.
async function touchEveryRow(isStillThere: () => void) {
  for (const title of rowTitles) {
    for (const touch of ["click", "{Enter}", " "]) {
      const toggle = await rowButton(title);
      if (touch === "click") await userEvent.click(toggle);
      else {
        act(() => toggle.focus());
        await userEvent.keyboard(touch);
      }
      isStillThere();
    }
    act(() => screen.getByRole("heading", { name: title }).focus());
  }
}

async function readAgain() {
  act(() => focusManager.setFocused(false));
  act(() => focusManager.setFocused(true));
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  focusManager.setFocused(undefined);
}

async function toKey() {
  await openRow(twoSteps);
  await click("Ativar");
  await type("Senha atual", "senha");
  await click("Continuar");
  await screen.findByRole("heading", { name: /^Etapa 2/ });
}

async function toCodes() {
  await toKey();
  await click("Continuar");
  await type("Código do aplicativo", "123456");
  await click("Ativar verificação");
  await screen.findByRole("heading", { name: /^Etapa 4/ });
}

async function askForTheCode(name: string, address: string, text: string) {
  await openRow("E-mail e celular");
  await click(name);
  await type(address, text);
  await type("Senha atual", "senha");
  await click("Enviar código");
}

describe("what no touch may lose", () => {
  const seesTheCodes = () => {
    for (const code of recoveryCodes) expect(screen.getByText(code)).toBeVisible();
  };

  it("keeps the recovery codes through every row, every other button and every reading", async () => {
    renderPage();
    await toCodes();
    expect(await rowButton(twoSteps)).toHaveAttribute("aria-disabled", "true");
    await touchEveryRow(seesTheCodes);
    for (const title of rowTitles) await openRow(title);
    const enabled = screen.getAllByRole("button").filter((found) => !(found as HTMLButtonElement).disabled);
    expect(enabled.length).toBeGreaterThan(rowTitles.length);
    for (const found of enabled) {
      if (found.isConnected) await userEvent.click(found);
      seesTheCodes();
    }
    await readAgain();
    server.use(http.get("*/api/two-factor", () => fail(500)));
    await readAgain();
    seesTheCodes();

    await userEvent.click(screen.getByRole("checkbox", { name: "Guardei os códigos em um lugar seguro." }));
    await click("Concluir");
    expect(screen.queryByText(recoveryCodes[0])).not.toBeInTheDocument();
    expect(await rowButton(twoSteps)).toHaveAttribute("aria-expanded", "true");
  });

  it("keeps the recovery codes when the person goes to another page and comes back", async () => {
    const client = testClient();
    const inMode = (mode: "visible" | "hidden") => (
      <QueryClientProvider client={client}>
        <NuqsTestingAdapter hasMemory>
          <Activity mode={mode}>
            <SecurityPage />
          </Activity>
        </NuqsTestingAdapter>
      </QueryClientProvider>
    );
    const { rerender } = render(inMode("visible"));
    await toCodes();
    rerender(inMode("hidden"));
    rerender(inMode("visible"));
    // No form is open any more: only the codes hold the row.
    seesTheCodes();
    expect(await rowButton(twoSteps)).toHaveAttribute("aria-disabled", "true");
    await touchEveryRow(seesTheCodes);
  });

  it("keeps the doubt about the two steps while the reading that would end it does not come", async () => {
    const realTimeout = AbortSignal.timeout.bind(AbortSignal);
    const timeout = vi.spyOn(AbortSignal, "timeout").mockImplementation(() => realTimeout(50));
    onTestFinished(() => timeout.mockRestore());
    renderPage();
    await toKey();
    server.use(
      http.post("*/api/two-factor/confirm", () => HttpResponse.error()),
      http.get("*/api/two-factor", () => delay("infinite")),
    );
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
    await button("Conferir de novo");
    await click("Cancelar");
    const seesTheDoubt = () => {
      expect(screen.getByText(/^Não apague o Imobflix do aplicativo autenticador/)).toBeVisible();
      expect(screen.getByRole("button", { name: "Conferir de novo" })).toBeVisible();
    };
    // The reading did not fail, it is only late: nothing but the doubt holds the row.
    expect(screen.queryByText("Não foi possível carregar a verificação em duas etapas.")).not.toBeInTheDocument();
    expect(await rowButton(twoSteps)).toHaveAttribute("aria-disabled", "true");
    await touchEveryRow(seesTheDoubt);
  });

  it.each([
    ["Alterar e-mail", "Novo e-mail", "nova@exemplo.com", "Código do e-mail"],
    ["Alterar celular", "Novo celular com DDD", "11988887777", "Código do celular"],
  ])("%s: keeps the code that was already sent, and what was typed of it", async (name, address, text, code) => {
    renderPage();
    await askForTheCode(name, address, text);
    await screen.findByLabelText(code);
    await type(code, "123");
    expect(await rowButton("E-mail e celular")).toHaveAttribute("aria-disabled", "true");
    await touchEveryRow(() => {
      expect(screen.getByLabelText(code)).toHaveValue("123");
      expect(screen.getByLabelText(code)).toBeVisible();
    });
    await click("Cancelar");
    await press("E-mail e celular");
    expect(await rowButton("E-mail e celular")).toHaveAttribute("aria-expanded", "false");
  });

  it("keeps the key of the two steps", async () => {
    renderPage();
    await toKey();
    await touchEveryRow(() => expect(screen.getByRole("heading", { name: /^Etapa 2/ })).toBeVisible());
    await click("Continuar");
    await touchEveryRow(() => expect(screen.getByRole("heading", { name: /^Etapa 3/ })).toBeVisible());
  });

  it.each<[RowTitle, string]>([
    ["E-mail e celular", "Alterar e-mail"],
    ["E-mail e celular", "Alterar celular"],
    ["Senha", "Alterar senha"],
    [twoSteps, "Ativar"],
    ["Baixar meus dados", "Preparar o arquivo"],
  ])("%s: the open form of %s does not close with its row", async (title, name) => {
    renderPage();
    await openRow(title);
    await click(name);
    await screen.findByLabelText("Senha atual");
    await type("Senha atual", "digitada");
    await touchEveryRow(() => {
      expect(screen.getByLabelText("Senha atual")).toHaveValue("digitada");
      expect(screen.getByLabelText("Senha atual")).toBeVisible();
    });
  });

  it("keeps the row while the password is on its way", async () => {
    let arrive = () => {};
    const arrived = new Promise<void>((resolve) => (arrive = resolve));
    server.use(
      http.put("*/api/password", async () => {
        await arrived;
        return fail(500);
      }),
    );
    renderPage();
    await openRow("Senha");
    await click("Alterar senha");
    await type("Senha atual", "antiga");
    await type("Nova senha", "senhalonga1!");
    await click("Alterar senha");
    await button("Alterando…");
    await touchEveryRow(() => expect(screen.getByRole("button", { name: "Alterando…" })).toBeVisible());
    arrive();
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Não deu para confirmar se a senha foi alterada/);
    expect(screen.getByLabelText("Nova senha")).toHaveValue("senhalonga1!");
  });

  it.each([true, false])("hears the late answer to ending all the sessions, whoever tries to close the row, with success: %s", async (works) => {
    let arrive = () => {};
    const arrived = new Promise<void>((resolve) => (arrive = resolve));
    server.use(
      http.delete("*/api/sessions", async () => {
        await arrived;
        return works ? new HttpResponse(null, { status: 204 }) : fail(429, "rate_limited", null, "Muitas", 61);
      }),
    );
    renderPage();
    await openRow(devices);
    await click("Encerrar todas as sessões");
    await click("Encerrar todas");
    await waitFor(async () => expect(await rowButton(devices)).toHaveAttribute("aria-disabled", "true"));
    await touchEveryRow(() => expect(screen.getByRole("button", { name: "Encerrando…" })).toBeVisible());
    arrive();
    if (works) await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessoes-encerradas"));
    else {
      expect(await screen.findByText(/^Muitas tentativas/)).toBeInTheDocument();
      await waitFor(async () => expect(await rowButton(devices)).toHaveAttribute("aria-disabled", "false"));
    }
  });

  describe("when the list of devices comes back after a failure that opened its row", () => {
    const openFailed = async () => {
      server.use(http.get("*/api/sessions", () => fail(500)));
      renderPage();
      await screen.findByText("Não foi possível carregar suas sessões.");
      await click("Encerrar todas as sessões");
    };
    const listComesBack = async () => {
      server.use(http.get("*/api/sessions", () => HttpResponse.json({ data: state.sessions, meta: { page: 1, per_page: 20, total: 3 } })));
      await readAgain();
      expect(await screen.findByText("Em uso agora")).toBeInTheDocument();
    };

    it.each([true, false])("the answer to ending all of them is still heard, with success: %s", async (works) => {
      let arrive = () => {};
      const arrived = new Promise<void>((resolve) => (arrive = resolve));
      server.use(
        http.delete("*/api/sessions", async () => {
          await arrived;
          return works ? new HttpResponse(null, { status: 204 }) : fail(429, "rate_limited", null, "Muitas", 61);
        }),
      );
      await openFailed();
      await click("Encerrar todas");
      await button("Encerrando…");
      await listComesBack();
      await press(devices);
      expect(await button("Encerrando…")).toBeVisible();
      arrive();
      if (works) await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessoes-encerradas"));
      else expect(await screen.findByText(/^Muitas tentativas/)).toBeInTheDocument();
    });

    it("the open question stays, and after it only the person closes the row", async () => {
      await openFailed();
      await listComesBack();
      expect(screen.getByRole("alertdialog", { name: "Encerrar todas as sessões?" })).toBeVisible();
      await click("Cancelar");
      expect(await rowButton(devices)).toHaveAttribute("aria-expanded", "true");
      await press(devices);
      await says(devices, "3, com este");
    });
  });

  it("keeps in sight that the codes never arrived", async () => {
    server.use(
      http.post("*/api/two-factor/confirm", () => {
        state.twoFactor = { enabled: true, recovery_codes_left: 10 };
        return HttpResponse.error();
      }),
    );
    renderPage();
    await toKey();
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
    await screen.findByText(/os códigos de recuperação não apareceram aqui/);
    await touchEveryRow(() => expect(screen.getByText(/os códigos de recuperação não apareceram aqui/)).toBeVisible());
    server.use(http.get("*/api/two-factor", () => fail(500)));
    await readAgain();
    expect(screen.getByText(/os códigos de recuperação não apareceram aqui/)).toBeVisible();
  });

  it("keeps in sight that nobody knows whether the two steps are on", async () => {
    server.use(http.post("*/api/two-factor/confirm", () => fail(500)));
    renderPage();
    await toKey();
    server.use(http.get("*/api/two-factor", () => fail(500)));
    await click("Continuar");
    await type("Código do aplicativo", "123456");
    await click("Ativar verificação");
    await click("Cancelar");
    const doubt = /^Não apague o Imobflix do aplicativo autenticador: ele pode/;
    await screen.findByText(doubt);
    await touchEveryRow(() => expect(screen.getByText(doubt)).toBeVisible());
    expect(await button("Conferir de novo")).toBeVisible();
  });

  it("keeps the notice and the button to end the sessions after the e-mail changed", async () => {
    renderPage();
    await askForTheCode("Alterar e-mail", "Novo e-mail", "nova@exemplo.com");
    await screen.findByLabelText("Código do e-mail");
    await type("Código do e-mail", "123456");
    await click("Confirmar");
    await screen.findByText("Avisamos no seu e-mail anterior.");
    await press("E-mail e celular");
    expect(screen.getByText("Avisamos no seu e-mail anterior.")).toBeVisible();
    expect(await button("Encerrar todas as sessões")).toBeVisible();
  });
});

describe("what a closed row says", () => {
  it("starts with every row closed, without the e-mail, the phone or a field in the page", async () => {
    renderPage();
    await says(twoSteps, "Desativada");
    await says(devices, "3, com este");
    await says("E-mail e celular", "");
    await says("Senha", "");
    await says("Baixar meus dados", "");
    for (const title of rowTitles) expect(await rowButton(title)).toHaveAttribute("aria-expanded", "false");
    expect(document.body).not.toHaveTextContent(/ana@|exemplo\.com|91234|5678/);
    expect(document.querySelector("input:not([type=checkbox])")).toBeNull();
    expect(screen.getByRole("link", { name: "Ver atividade" })).toBeVisible();
    expect(await screen.findByRole("checkbox", { name: /^Quero receber novidades/ })).toBeVisible();
  });

  it.each([
    [10, "Ativada"],
    [4, "Ativada"],
    [3, "Ativada · Restam poucos códigos"],
    [1, "Ativada · Restam poucos códigos"],
    [0, "Ativada · Nenhum código de recuperação"],
  ])("with %i codes left: %s", async (recovery_codes_left, text) => {
    state.twoFactor = { enabled: true, recovery_codes_left };
    renderPage();
    await says(twoSteps, text);
  });

  it("counts the devices by the total, and not by the page of the list", async () => {
    server.use(
      http.get("*/api/sessions", () =>
        HttpResponse.json({ data: state.sessions, meta: { page: 1, per_page: 20, total: 45 } }),
      ),
    );
    renderPage();
    await says(devices, "45, com este");
  });

  it("says when there is only this device", async () => {
    state.sessions = state.sessions.slice(0, 1);
    renderPage();
    await says(devices, "Só este");
  });

  it("says that it is loading, also over what was read in another visit", async () => {
    const client = testClient();
    const before = renderPage({ client });
    await says(twoSteps, "Desativada");
    await says(devices, "3, com este");
    before.unmount();
    server.use(
      http.get("*/api/two-factor", () => delay("infinite")),
      http.get("*/api/sessions", () => delay("infinite")),
    );
    renderPage({ client });
    await says(twoSteps, "Carregando…");
    await says(devices, "Carregando…");
  });

  it.each([false, true])("opens a row that could not be read, and never says how it was, read before: %s", async (wasRead) => {
    const down = () =>
      server.use(http.get("*/api/two-factor", () => fail(500)), http.get("*/api/sessions", () => fail(500)));
    if (!wasRead) down();
    renderPage();
    if (wasRead) {
      await says(twoSteps, "Desativada");
      await says(devices, "3, com este");
      down();
      await readAgain();
    }
    expect(await screen.findByText("Não foi possível carregar a verificação em duas etapas.")).toBeVisible();
    expect(await screen.findByText("Não foi possível carregar suas sessões.")).toBeVisible();
    await touchEveryRow(() => {
      expect(screen.getByText("Não foi possível carregar a verificação em duas etapas.")).toBeVisible();
      expect(screen.getByText("Não foi possível carregar suas sessões.")).toBeVisible();
    });
    const row = within(screen.getByRole("region", { name: twoSteps }));
    expect(row.getByRole("button", { name: "Tentar novamente" })).toBeVisible();
    expect(screen.getByRole("region", { name: twoSteps })).not.toHaveTextContent(/Ativada|Desativada/);
    expect(screen.getByRole("region", { name: devices })).not.toHaveTextContent(/com este|Só este/);

    server.use(http.get("*/api/two-factor", () => ok(state.twoFactor)));
    await userEvent.click(row.getByRole("button", { name: "Tentar novamente" }));
    expect(await row.findByText("Desativada")).toBeVisible();
    expect(screen.getByRole("heading", { name: twoSteps })).toHaveFocus();
  });
});

describe("opening and closing", () => {
  it("reads nothing more when the rows open", async () => {
    const asked: string[] = [];
    renderPage();
    await says(twoSteps, "Desativada");
    await says(devices, "3, com este");
    const note = ({ request }: { request: Request }) => void asked.push(`${request.method} ${request.url}`);
    server.events.on("request:start", note);
    for (const title of rowTitles) await openRow(title);
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    server.events.removeListener("request:start", note);
    expect(asked).toEqual([]);
  });

  it("forgets what was typed on Cancelar, and takes the content away with the row", async () => {
    renderPage();
    await openRow("Senha");
    await click("Alterar senha");
    await type("Senha atual", "segredo");
    await click("Cancelar");
    expect(await button("Alterar senha")).toHaveFocus();
    await press("Senha");
    expect(screen.queryByText(/^Seu acesso continua aberto aqui/)).not.toBeInTheDocument();
    await press("Senha");
    await click("Alterar senha");
    expect(screen.getByLabelText("Senha atual")).toHaveValue("");
  });

  it("keeps the doubt about the password through closing the row", async () => {
    server.use(http.put("*/api/password", () => HttpResponse.error()));
    renderPage();
    await openRow("Senha");
    await click("Alterar senha");
    await type("Senha atual", "antiga");
    await type("Nova senha", "senhalonga1!");
    await click("Alterar senha");
    await screen.findByRole("alert");
    await click("Cancelar");
    await press("Senha");
    await press("Senha");
    await click("Alterar senha");
    expect(screen.getByText(/Se não funcionar, use a de antes\.$/)).toBeInTheDocument();
  });

  it("opens Senha with the focus on its title when the address asks for it, on arrival and on the open page", async () => {
    window.history.replaceState(null, "", "/configuracoes/seguranca#senha");
    renderPage();
    expect(await rowButton("Senha")).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("heading", { name: "Senha" })).toHaveFocus();
    await press("Senha");
    expect(await rowButton("Senha")).toHaveAttribute("aria-expanded", "false");
    act(() => void window.dispatchEvent(new HashChangeEvent("hashchange")));
    expect(await rowButton("Senha")).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("heading", { name: "Senha" })).toHaveFocus();
  });

  it("opens the devices for a page of the address, and lets the person close them", async () => {
    state.sessions = Array.from({ length: 25 }, (_, index) => ({ ...phone, id: `s${index}` }));
    renderPage({ searchParams: "?pagina=2" });
    expect(await screen.findByText(/^Página 2 de 2/)).toBeVisible();
    await press(devices);
    await says(devices, "25, com este");
    await press(devices);
    await click("Anterior");
    expect(await screen.findByText(/^Página 1 de 2/)).toBeVisible();
  });

  it("stays open for a page of the address that is past the end", async () => {
    renderPage({ searchParams: "?pagina=9" });
    expect(await screen.findByText("Em uso agora")).toBeVisible();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByText("Em uso agora")).toBeVisible();
  });
});
