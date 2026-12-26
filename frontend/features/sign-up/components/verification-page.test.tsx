import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import type { SignUp } from "../api/use-sign-up";
import { readSignUpDraft, saveSignUpDraft } from "./sign-up-draft";
import { fail, ok, renderPage, signedIn, signedOut, signUp, urls } from "./test-support";
import { VerificationPage } from "./verification-page";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

let current: SignUp | null;

beforeEach(() => {
  vi.mocked(replaceDocument).mockReset();
  current = signUp();
  server.use(
    ...signedOut(),
    http.get(urls.current, () => (current ? ok(current) : fail(401))),
  );
});

const hold = (response: () => Response) => {
  let finish = () => {};
  const wait = new Promise<void>((resolve) => (finish = resolve));
  return { finish: () => finish(), respond: () => wait.then(response) };
};
const now = { resend_available_at: null };
const section = (name: string) => within(screen.getByRole("region", { name }));
const emailCode = () => screen.findByLabelText("Código do e-mail");
const phoneCode = () => screen.findByLabelText("Código do celular");

async function confirmEmail(code = "123456") {
  await userEvent.type(await emailCode(), code);
  await userEvent.click(screen.getByRole("button", { name: "Confirmar e-mail" }));
}
async function confirmPhone(code = "123456") {
  await userEvent.type(await phoneCode(), code);
  await userEvent.click(screen.getByRole("button", { name: "Confirmar celular" }));
}
const answer = (data: SignUp) => {
  current = data.completed ? null : data;
  return ok(data);
};

describe("page states", () => {
  it("shows a busy skeleton while loading", async () => {
    const { finish, respond } = hold(() => ok(signUp()));
    server.use(http.get(urls.current, respond));
    renderPage(<VerificationPage />);
    expect((await screen.findByText("Carregando…")).parentElement).toHaveAttribute("aria-busy", "true");
    finish();
    expect(await emailCode()).toBeInTheDocument();
  });

  it("recovers from a load error", async () => {
    server.use(http.get(urls.current, () => fail(500), { once: true }));
    renderPage(<VerificationPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    expect(await emailCode()).toBeInTheDocument();
  });

  it("says there is no sign-up in progress", async () => {
    current = null;
    renderPage(<VerificationPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Nenhum cadastro em andamento" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Fazer cadastro" })).toHaveAttribute("href", "/cadastro");
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar");
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("opens in the real state of each channel, with the addresses and one-time-code only on the phone", async () => {
    renderPage(<VerificationPage />);
    expect(await emailCode()).toHaveAttribute("autocomplete", "off");
    expect(await phoneCode()).toHaveAttribute("autocomplete", "one-time-code");
    expect(screen.getByText("Código enviado para ana@exemplo.com.")).toBeInTheDocument();
    expect(screen.getByText(/^Código enviado por WhatsApp/)).toHaveTextContent("Código enviado por WhatsApp para (11) 91234-5678.");
    expect(section("E-mail").getByText(/^Reenviar em (1:00|0:5\d)$/)).toBeInTheDocument();
    expect(screen.queryByText(/SMS/)).not.toBeInTheDocument();
  });

  it("shows a confirmed e-mail without its form and hides Corrigir meus dados", async () => {
    current = signUp({ email: { state: "confirmed" } });
    renderPage(<VerificationPage />);
    expect(await screen.findByText("E-mail confirmado")).toBeInTheDocument();
    expect(screen.queryByLabelText("Código do e-mail")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Corrigir meus dados" })).not.toBeInTheDocument();
    expect(await phoneCode()).toBeInTheDocument();
  });

  it.each([
    ["code_expired", "Este código expirou. Peça um novo."],
    ["code_blocked", "Código bloqueado por excesso de tentativas. Peça um novo."],
  ] as const)("shows %s on the field after a reload, with resend available", async (state, message) => {
    current = signUp({ email: { state, ...now } });
    renderPage(<VerificationPage />);
    expect(await emailCode()).toHaveAccessibleDescription(message);
    expect(section("E-mail").getByRole("button", { name: "Reenviar código" })).toHaveAttribute("aria-disabled", "false");
  });

  it("keeps the typed data for Corrigir meus dados, never the password", async () => {
    saveSignUpDraft({ name: "Ana Exemplo" });
    renderPage(<VerificationPage />);
    const link = await screen.findByRole("link", { name: "Corrigir meus dados" });
    link.addEventListener("click", (event) => event.preventDefault());
    await userEvent.click(link);
    expect(readSignUpDraft()).toEqual({ name: "Ana Exemplo", email: "ana@exemplo.com", phone: "(11) 91234-5678" });
  });
});

describe("confirming", () => {
  it("does not spend an attempt on an incomplete code", async () => {
    renderPage(<VerificationPage />);
    await confirmEmail("123");
    expect(await emailCode()).toHaveAccessibleDescription("Digite os 6 números do código.");
  });

  it("confirms one channel, moves the focus to the other code and announces it", async () => {
    server.use(http.post(urls.confirm, () => answer(signUp({ email: { state: "confirmed" } }))));
    renderPage(<VerificationPage />);
    await confirmEmail();
    expect(await screen.findByText("E-mail confirmado")).toBeInTheDocument();
    expect(screen.getByText("E-mail confirmado").closest("[role=status]")).toBeInTheDocument();
    expect(await phoneCode()).toHaveFocus();
  });

  it("keeps the other section usable while one is confirming", async () => {
    const { finish, respond } = hold(() => answer(signUp({ email: { state: "confirmed" } })));
    server.use(http.post(urls.confirm, respond));
    renderPage(<VerificationPage />);
    await confirmEmail();
    expect(await screen.findByRole("button", { name: "Confirmando…" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirmar celular" })).toHaveAttribute("aria-disabled", "false");
    finish();
    expect(await screen.findByText("E-mail confirmado")).toBeInTheDocument();
  });

  it.each([
    ["code_invalid", "Código incorreto. Confira e tente de novo."],
    ["code_expired", "Este código expirou. Peça um novo."],
    ["code_blocked", "Código bloqueado por excesso de tentativas. Peça um novo."],
  ])("shows %s on the field, focused with its text selected", async (code, message) => {
    server.use(http.post(urls.confirm, () => fail(422, code, "code", message)));
    renderPage(<VerificationPage />);
    await confirmEmail();
    const input = (await emailCode()) as HTMLInputElement;
    await waitFor(() => expect(input).toHaveAccessibleDescription(message));
    expect(input).toHaveFocus();
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 6]);
  });

  it("offers sign-in or another number when the phone is in use, only after the right code", async () => {
    server.use(
      http.post(urls.confirm, () => {
        current = signUp({ phone: { state: "in_use", ...now } });
        return fail(422, "validation_error", "phone", "Este celular já está em uso em outro cadastro.");
      }),
    );
    renderPage(<VerificationPage />);
    await confirmPhone();
    expect(await screen.findByText("Este celular já está em uso em outro cadastro.")).toBeInTheDocument();
    const phone = section("Celular");
    expect(phone.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar");
    expect(phone.getByRole("button", { name: "Usar outro número" })).toBeInTheDocument();
    expect(phone.queryByRole("button", { name: /Reenviar/ })).not.toBeInTheDocument();
    expect(phone.getByRole("heading", { level: 2 })).toHaveFocus();
  });

  it("shows a network failure in the section and keeps the code", async () => {
    server.use(http.post(urls.confirm, () => HttpResponse.error()));
    renderPage(<VerificationPage />);
    await confirmEmail();
    expect(await section("E-mail").findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o e-mail foi confirmado. Verifique sua conexão e toque de novo em Confirmar e-mail.",
    );
    expect(await emailCode()).toHaveValue("123456");
    expect(replaceDocument).not.toHaveBeenCalled();
  });
});

describe("after both channels", () => {
  const complete = () =>
    http.post(urls.confirm, () =>
      answer(signUp({ email: { state: "confirmed" }, phone: { state: "confirmed" }, completed: true })),
    );
  const start = () => (current = signUp({ email: { state: "confirmed" } }));

  it("announces it and opens the app, whose guard picks the next page", async () => {
    start();
    server.use(complete());
    renderPage(<VerificationPage />);
    await confirmPhone();
    expect(await screen.findByText("Tudo certo. Abrindo sua conta…")).toBeInTheDocument();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    expect(replaceDocument).toHaveBeenCalledOnce();
  });

  it.each([
    ["signed in", () => [signedIn()], "/"],
    ["signed out", signedOut, "/entrar"],
  ])("follows GET /me when the last confirm answers 500 but finished the sign-up, %s", async (_, me, path) => {
    start();
    server.use(
      ...me(),
      http.post(urls.confirm, () => {
        current = null;
        return fail(500);
      }),
    );
    renderPage(<VerificationPage />);
    await confirmPhone();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(path));
  });

  it("offers a retry when GET /me fails", async () => {
    current = null;
    server.use(http.get(urls.me, () => fail(500), { once: true }), signedIn());
    renderPage(<VerificationPage />);
    expect(await screen.findByText("Não foi possível abrir sua conta")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });

  it("goes to sign-in when both are confirmed but this tab did not complete it", async () => {
    current = signUp({ email: { state: "confirmed" }, phone: { state: "confirmed" } });
    renderPage(<VerificationPage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar"));
  });

  it("goes to the app when the sign-up is over and the person is signed in", async () => {
    current = null;
    server.use(signedIn());
    renderPage(<VerificationPage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });
});

describe("resending", () => {
  beforeEach(() => {
    current = signUp({ email: now, phone: now });
  });
  const resend = async (name: string) => {
    await emailCode();
    await userEvent.click(section(name).getByRole("button", { name: "Reenviar código" }));
  };

  it("clears the field, says so, keeps the focus on the button and starts its own timer", async () => {
    server.use(http.post(urls.codes, () => answer(signUp({ phone: now }))));
    renderPage(<VerificationPage />);
    await userEvent.type(await emailCode(), "111111");
    await resend("E-mail");
    expect(await screen.findByText("Novo código enviado. O anterior não vale mais.")).toBeInTheDocument();
    expect(await emailCode()).toHaveValue("");
    const button = section("E-mail").getByRole("button", { name: "Reenviar código, disponível em instantes" });
    expect(button).toHaveFocus();
    expect(section("Celular").getByRole("button", { name: "Reenviar código" })).toHaveAttribute("aria-disabled", "false");
  });

  it.each([
    ["E-mail", "Não conseguimos enviar o código agora. Tente de novo em alguns minutos."],
    ["Celular", "Não conseguimos enviar pelo WhatsApp. Confira se o número tem WhatsApp e tente de novo."],
  ])("lets %s be sent again at once after a 502", async (name, message) => {
    server.use(
      http.post(urls.codes, () => {
        current = signUp({
          email: name === "E-mail" ? { state: "send_failed", ...now } : now,
          phone: name === "Celular" ? { state: "send_failed", ...now } : now,
        });
        return fail(502, "external_service_error");
      }),
    );
    renderPage(<VerificationPage />);
    await resend(name);
    expect(await section(name).findByRole("alert")).toHaveTextContent(message);
    expect(section(name).getByRole("button", { name: "Reenviar código" })).toHaveAttribute("aria-disabled", "false");
    await waitFor(() => expect(section(name).queryByText(/^Código enviado/)).not.toBeInTheDocument());
  });

  it.each([
    ["daily_limit_reached", "Você atingiu o limite de códigos de hoje. Tente de novo amanhã."],
    ["sending_unavailable", "O envio de códigos está indisponível no momento. Tente de novo mais tarde."],
  ] as const)("hides the resend after %s and still takes a received code", async (code, message) => {
    server.use(
      http.post(urls.codes, () => {
        current = signUp({ phone: { resend_block: code } });
        return fail(429, code, null, "x", 40_000);
      }),
    );
    renderPage(<VerificationPage />);
    await resend("Celular");
    const phone = section("Celular");
    expect(await phone.findByRole("alert")).toHaveTextContent(message);
    expect(phone.queryByRole("button", { name: /Reenviar/ })).not.toBeInTheDocument();
    expect(phone.getByRole("button", { name: "Usar outro número" })).toBeInTheDocument();
    expect(phone.getByRole("heading", { level: 2 })).toHaveFocus();
    expect(await phoneCode()).toBeEnabled();
  });

  it("never says that a new code failed when the answer was lost", async () => {
    server.use(
      http.post(urls.codes, () => fail(500, "internal")),
      http.put(urls.phone, () => fail(500, "internal")),
    );
    renderPage(<VerificationPage />);
    await resend("E-mail");
    expect(await section("E-mail").findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o código foi enviado. Veja se ele chegou antes de pedir outro: só o último código vale.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Usar outro número" }));
    await userEvent.type(screen.getByLabelText("Novo celular com DDD"), "21987654321");
    await userEvent.click(screen.getByRole("button", { name: "Enviar código" }));
    expect(await section("Celular").findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o código foi enviado. Toque de novo em Enviar código; se chegar mais de um, use o último.",
    );
  });

  it("shows the wait of a 429", async () => {
    server.use(http.post(urls.codes, () => fail(429, "rate_limited", null, "x", 42)));
    renderPage(<VerificationPage />);
    await resend("E-mail");
    expect(await section("E-mail").findByRole("alert")).toHaveTextContent("Muitas tentativas. Tente de novo em 1 minuto.");
  });

  it("shows the confirmed state after a 409 from another tab", async () => {
    server.use(
      http.post(urls.codes, () => {
        current = signUp({ email: { state: "confirmed" } });
        return fail(409, "conflict");
      }),
    );
    renderPage(<VerificationPage />);
    await resend("E-mail");
    expect(await screen.findByText("E-mail confirmado")).toBeInTheDocument();
  });
});

describe("using another number", () => {
  const open = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "Usar outro número" }));
    return screen.getByLabelText("Novo celular com DDD");
  };
  const change = async () => {
    await userEvent.type(await open(), "21987654321");
    await userEvent.click(screen.getByRole("button", { name: "Enviar código" }));
  };

  it("opens focused, validates and gives the focus back on Cancelar", async () => {
    renderPage(<VerificationPage />);
    const input = await open();
    expect(input).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Enviar código" }));
    expect(input).toHaveAccessibleDescription("Informe um celular do Brasil com DDD.");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(screen.getByRole("button", { name: "Usar outro número" })).toHaveFocus();
  });

  it("replaces an in-use number and keeps the e-mail confirmed", async () => {
    current = signUp({ email: { state: "confirmed" }, phone: { state: "in_use", ...now } });
    let body: unknown;
    server.use(
      http.put(urls.phone, async ({ request }) => {
        body = await request.json();
        return answer(signUp({ email: { state: "confirmed" }, phone: { address: "+5521987654321" } }));
      }),
    );
    renderPage(<VerificationPage />);
    await change();
    await screen.findByText("(21) 98765-4321");
    expect(screen.getByText(/^Código enviado por WhatsApp/)).toHaveTextContent("para (21) 98765-4321.");
    expect(body).toEqual({ phone: "(21) 98765-4321" });
    expect(await phoneCode()).toHaveFocus();
    expect(screen.getByText("E-mail confirmado")).toBeInTheDocument();
  });

  it.each([
    [502, "external_service_error", "Não conseguimos enviar pelo WhatsApp. Confira se o número tem WhatsApp e tente de novo."],
    [429, "sending_unavailable", "O envio de códigos está indisponível no momento. Tente de novo mais tarde."],
  ])("shows the new number after %i %s, which did replace it", async (status, code, message) => {
    server.use(
      http.put(urls.phone, () => {
        current = signUp({ phone: { address: "+5521987654321", state: "send_failed", ...now } });
        return fail(status, code, null, "x", 60);
      }),
    );
    renderPage(<VerificationPage />);
    await change();
    expect(await screen.findByText("(21) 98765-4321")).toBeInTheDocument();
    expect(section("Celular").getByRole("alert")).toHaveTextContent(message);
    expect(await phoneCode()).toBeInTheDocument();
  });

  it.each([
    ["rate_limited", "Muitas tentativas. Tente de novo em 1 minuto."],
    ["daily_limit_reached", "Você atingiu o limite de códigos de hoje. Tente de novo amanhã."],
  ])("stays on the form after %s, which changed nothing", async (code, message) => {
    server.use(http.put(urls.phone, () => fail(429, code, null, "x", 60)));
    renderPage(<VerificationPage />);
    await change();
    expect(await section("Celular").findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByLabelText("Novo celular com DDD")).toHaveValue("(21) 98765-4321");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(section("Celular").queryByRole("alert")).not.toBeInTheDocument();
  });
});
