import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { SignInPage } from "./sign-in-page";

vi.mock("next/navigation", () => ({ useSearchParams: () => new URLSearchParams(window.location.search) }));
vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

const fail = (status: number, field: string | null = null, message = "Erro", headers = {}) =>
  HttpResponse.json({ error: { code: "error", message, field } }, { status, headers });
const signIn = (respond: (request: Request) => Response | Promise<Response>) =>
  http.post("*/api/sign-in", ({ request }) => respond(request));

function renderPage(search = "") {
  window.history.replaceState(null, "", `/entrar${search}`);
  render(
    <QueryClientProvider client={createQueryClient()}>
      <SignInPage />
    </QueryClientProvider>,
  );
}

const email = () => screen.getByLabelText("E-mail");
const password = () => screen.getByLabelText("Senha");

async function fillAndSubmit() {
  await userEvent.type(email(), "ana@exemplo.com");
  await userEvent.type(password(), "senhalonga1!");
  await userEvent.click(screen.getByRole("button", { name: "Entrar" }));
}

beforeEach(() =>
  server.use(
    http.get("*/api/me", () => fail(401)),
    http.get("*/api/sign-ups", () => HttpResponse.json({ data: { open: true } })),
  ),
);
afterEach(() => {
  vi.unstubAllEnvs();
  vi.mocked(replaceDocument).mockReset();
});

describe("SignInPage", () => {
  it("says what the site is, and shows the address of the support", () => {
    vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
    renderPage();
    expect(screen.getByText("Imobflix: clientes, negócios e finanças do corretor de imóveis.")).toBeInTheDocument();
    expect(screen.getByText(/^Dúvidas\?/)).toHaveTextContent("Dúvidas? Escreva para suporte@exemplo.com.");
  });

  it.each([
    ["", "/"],
    ["?voltar=/clientes", "/clientes"],
    ["?voltar=//evil.example", "/"],
  ])("signs in from /entrar%s and goes to %s", async (search, path) => {
    let body: unknown;
    server.use(signIn(async (request) => {
      body = await request.json();
      return HttpResponse.json({ data: { status: "signed_in" } });
    }));
    renderPage(search);
    await fillAndSubmit();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(path));
    expect(body).toEqual({ email: "ana@exemplo.com", password: "senhalonga1!" });
    expect(screen.getByRole("button", { name: "Entrando…" })).toHaveAttribute("aria-disabled", "true");
  });

  it("goes to the verification step when the phone is still to be confirmed", async () => {
    server.use(signIn(() => HttpResponse.json({ data: { status: "verification_required" } })));
    renderPage("?voltar=/clientes");
    await fillAndSubmit();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/cadastro/verificacao"));
  });

  it.each(["", "?voltar=%2Fclientes%3Fpage%3D2"])(
    "goes to the second step from /entrar%s and keeps the return page",
    async (search) => {
      server.use(signIn(() => HttpResponse.json({ data: { status: "second_step_required" } })));
      renderPage(search);
      await fillAndSubmit();
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith(`/entrar/verificacao${search}`));
    },
  );

  it("asks for empty fields without calling the API and focuses the first one", async () => {
    renderPage();
    await userEvent.click(screen.getByRole("button", { name: "Entrar" }));
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(2);
    expect(email()).toHaveFocus();
    expect(email()).toHaveAccessibleDescription("Preencha este campo.");
  });

  it("on 401 shows one text, always with the sign-up help, clears the password and focuses it", async () => {
    server.use(signIn(() => fail(401, null, "Texto da API")));
    renderPage();
    await fillAndSubmit();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("E-mail ou senha incorretos.")).toBeInTheDocument();
    expect(
      await within(alert).findByText("Não terminou o cadastro? Faça o cadastro de novo com o mesmo e-mail."),
    ).toBeInTheDocument();
    expect(password()).toHaveValue("");
    expect(password()).toHaveFocus();
    expect(email()).toHaveValue("ana@exemplo.com");
    expect(screen.queryByText("Preencha este campo.")).not.toBeInTheDocument();
  });

  it.each([
    ["closed", 404, "Abra de novo o link do convite, neste navegador. Se ele não vale mais, peça outro a quem convidou você."],
    ["closed, with an invitation opened in this browser", 200, "Faça o cadastro de novo com o mesmo e-mail."],
    ["closed, with no answer about the invitation", 500, "Faça o cadastro de novo com o mesmo e-mail."],
  ])("on 401 with the sign-up %s, says what whoever stopped halfway can do", async (_, status, text) => {
    server.use(
      signIn(() => fail(401)),
      http.get("*/api/sign-ups", () => HttpResponse.json({ data: { open: false } })),
      http.get("*/api/opened-invitation", () => (status === 200 ? HttpResponse.json({ data: {} }) : fail(status))),
    );
    renderPage();
    await fillAndSubmit();
    expect(await screen.findByText(`Não terminou o cadastro? ${text}`)).toBeInTheDocument();
    expect(screen.getByText("E-mail ou senha incorretos.")).toBeInTheDocument();
  });

  it.each([
    [{ "Retry-After": "61" }, "Muitas tentativas. Tente de novo em 2 minutos."],
    [{}, "Muitas tentativas. Aguarde um pouco e tente de novo."],
  ])("on 429 with %o says how long to wait, points to the recovery and keeps the values", async (headers, text) => {
    server.use(signIn(() => fail(429, null, "Erro", headers)));
    renderPage();
    await fillAndSubmit();
    const alert = within(await screen.findByRole("alert"));
    expect(alert.getByText(text)).toBeInTheDocument();
    expect(alert.getByRole("link", { name: "Esqueci minha senha" })).toHaveAttribute("href", "/recuperar-senha");
    expect(password()).toHaveValue("senhalonga1!");
    expect(screen.getByRole("button", { name: "Entrar" })).toHaveAttribute("aria-disabled", "false");
  });

  it("puts a 422 on the e-mail field", async () => {
    server.use(signIn(() => fail(422, "email", "Informe um e-mail válido, como nome@exemplo.com.")));
    renderPage();
    await fillAndSubmit();
    expect(await screen.findByText("Informe um e-mail válido, como nome@exemplo.com.")).toBeInTheDocument();
    expect(email()).toHaveFocus();
    expect(email()).toHaveAttribute("aria-invalid", "true");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await userEvent.type(email(), "x");
    expect(email()).toHaveAttribute("aria-invalid", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    ["5xx", () => fail(500), "Não foi possível concluir. O problema é nosso, não da sua conexão. Tente de novo em alguns minutos."],
    ["network failure", () => HttpResponse.error(), "Não foi possível concluir. Verifique sua conexão e tente de novo."],
  ])("keeps the values on a %s", async (_name, respond, message) => {
    server.use(signIn(respond));
    renderPage();
    await fillAndSubmit();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(password()).toHaveValue("senhalonga1!");
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it.each([
    ["sessao-encerrada", "Sua sessão terminou. Entre de novo."],
    ["senha-alterada", "Senha alterada. Entre com a nova senha."],
  ])("shows the notice %s", (notice, text) => {
    renderPage(`?aviso=${notice}`);
    expect(screen.getByRole("status")).toHaveTextContent(text);
  });

  it.each(["constructor", "<b>x</b>"])("ignores the unknown notice %s", (notice) => {
    renderPage(`?aviso=${encodeURIComponent(notice)}`);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("sends whoever is already signed in to /", async () => {
    server.use(http.get("*/api/me", () => HttpResponse.json({ data: { id: "1", name: "Ana" } })));
    renderPage("?voltar=/clientes");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });

  it("links to recovery and sign-up, and never puts the password in the address", () => {
    renderPage();
    expect(screen.getByRole("link", { name: "Esqueci minha senha" })).toHaveAttribute("href", "/recuperar-senha");
    expect(screen.getByRole("link", { name: "Fazer cadastro" })).toHaveAttribute("href", "/cadastro");
    expect(email().closest("form")).toHaveAttribute("method", "post");
    expect(email()).toHaveAttribute("autocomplete", "username");
    expect(password()).toHaveAttribute("autocomplete", "current-password");
  });
});
