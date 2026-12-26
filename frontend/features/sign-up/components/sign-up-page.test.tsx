import { focusManager, onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { legalVersions, marketingConsentVersion, versionText } from "@/lib/legal";
import { replaceDocument } from "@/lib/session";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import { saveSignUpDraft } from "./sign-up-draft";
import { SignUpPage } from "./sign-up-page";
import { fail, ok, renderPage, signedIn, signedOut, signUp, urls } from "./test-support";

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));
vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  },
);

const access = (open: boolean, invitation: number) => [
  http.get(urls.signUps, () => HttpResponse.json({ data: { open } })),
  http.get("*/api/opened-invitation", () => HttpResponse.json({}, { status: invitation })),
];

const current = legalVersions[0];
afterEach(() => {
  vi.unstubAllEnvs();
  legalVersions.splice(0, Infinity, current);
});

beforeEach(() => {
  push.mockReset();
  vi.mocked(replaceDocument).mockReset();
  saveSignUpDraft({ name: "", email: "", phone: "" });
  server.use(
    ...signedOut(),
    http.get(urls.current, () => fail(401)),
    ...access(true, 404),
    termsInForce(current.number),
  );
});

const termsInForce = (version: string) => http.get(urls.terms, () => HttpResponse.json({ data: { version } }));

const openForm = async () => {
  renderPage(<SignUpPage />);
  await screen.findByLabelText("Nome completo");
};
const submit = () => userEvent.click(screen.getByRole("button", { name: "Continuar" }));
const terms = () => screen.getByRole("checkbox", { name: /^Li e aceito/ });
const marketing = () => screen.getByRole("checkbox", { name: "Quero receber novidades e ofertas do Imobflix" });

async function fill({ phone = "11912345678", password = "senhalonga1!" } = {}) {
  await userEvent.type(screen.getByLabelText("Nome completo"), " Ana Exemplo ");
  await userEvent.type(screen.getByLabelText("E-mail"), "Ana.Silva+x@gmail.com");
  await userEvent.click(screen.getByLabelText("Celular com DDD"));
  await userEvent.paste(phone);
  await userEvent.type(screen.getByLabelText("Senha"), password);
  await userEvent.click(terms());
}

function acceptSignUp() {
  const bodies: unknown[] = [];
  server.use(
    http.post(urls.signUps, async ({ request }) => {
      bodies.push(await request.json());
      return ok(signUp(), 201);
    }),
  );
  return bodies;
}

describe("SignUpPage", () => {
  it("starts with both checkboxes unticked and shows the version of the terms", async () => {
    await openForm();
    expect(terms()).not.toBeChecked();
    expect(marketing()).not.toBeChecked();
    expect(marketing()).toHaveAccessibleDescription("(opcional)");
    expect(await screen.findByText(versionText(current))).toBeInTheDocument();
  });

  it("opens the texts of the version read in a new tab without ticking the box", async () => {
    await openForm();
    await screen.findByText(versionText(current));
    for (const [name, href] of [
      ["Termos de uso (abre em nova aba)", `/termos/${current.number}`],
      ["Política de privacidade (abre em nova aba)", `/privacidade/${current.number}`],
    ]) {
      const link = screen.getByRole("link", { name });
      expect(link).toHaveAttribute("href", href);
      expect(link).toHaveAttribute("target", "_blank");
      await userEvent.click(link);
    }
    expect(terms()).not.toBeChecked();
  });

  it("shows every error on its field, focuses the first one and sends nothing", async () => {
    const bodies = acceptSignUp();
    await openForm();
    await submit();
    expect(screen.getByLabelText("Nome completo")).toHaveAccessibleDescription("Informe seu nome.");
    expect(screen.getByLabelText("Nome completo")).toHaveFocus();
    expect(screen.getByLabelText("E-mail")).toHaveAccessibleDescription("Informe um e-mail válido, como nome@exemplo.com.");
    expect(screen.getByLabelText("Celular com DDD")).toHaveAccessibleDescription(/^Informe um celular do Brasil com DDD\./);
    expect(screen.getByLabelText("Senha")).toHaveAccessibleDescription(/^Preencha este campo\./);
    expect(terms()).toHaveAccessibleDescription("Para continuar, aceite os termos.");
    expect(bodies).toHaveLength(0);
  });

  it("refuses a landline", async () => {
    const bodies = acceptSignUp();
    await openForm();
    await fill({ phone: "1132345678" });
    await submit();
    expect(screen.getByLabelText("Celular com DDD")).toBeInvalid();
    expect(bodies).toHaveLength(0);
  });

  it("sends the form with no marketing consent by default and opens the verification", async () => {
    const bodies = acceptSignUp();
    await openForm();
    await fill({ phone: "\u00a0+55\u00a011\u00a091234\u20115678\u00a0" });
    await submit();
    await waitFor(() => expect(push).toHaveBeenCalledWith("/cadastro/verificacao"));
    expect(screen.getByRole("button", { name: "Enviando…" })).toBeInTheDocument();
    expect(screen.queryByText("Você tem um cadastro em andamento.")).not.toBeInTheDocument();
    expect(bodies).toEqual([
      {
        name: "Ana Exemplo",
        email: "Ana.Silva+x@gmail.com",
        phone: "(11) 91234-5678",
        password: "senhalonga1!",
        terms: true,
        terms_version: current.number,
        marketing_consent: false,
        marketing_consent_version: marketingConsentVersion,
      },
    ]);
  });

  it("sends the marketing consent when ticked", async () => {
    const bodies = acceptSignUp();
    await openForm();
    await fill();
    await userEvent.click(marketing());
    await submit();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ marketing_consent: true })]));
  });

  it.each([
    ["email", "E-mail", "Não aceitamos e-mails temporários. Use outro endereço."],
    ["password", "Senha", "Esta senha é muito comum. Escolha outra."],
    ["phone", "Celular com DDD", "Informe um celular do Brasil com DDD."],
  ])("puts a 422 on %s on its field", async (field, label, message) => {
    server.use(http.post(urls.signUps, () => fail(422, "validation_error", field, message)));
    await openForm();
    await fill();
    await submit();
    await waitFor(() => expect(screen.getByLabelText(label)).toHaveAccessibleDescription(new RegExp(message)));
    expect(screen.getByLabelText(label)).toHaveFocus();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(push).not.toHaveBeenCalled();
  });

  it.each([
    ["429 with the wait", () => fail(429, "rate_limited", null, "x", 61), "Muitas tentativas. Tente de novo em 2 minutos."],
    ["429 without the wait", () => fail(429, "rate_limited"), "Muitas tentativas. Aguarde um pouco e tente de novo."],
    [
      "the daily limit",
      () => fail(429, "daily_limit_reached", null, "Você atingiu o limite de hoje. Tente de novo amanhã.", 50_000),
      "Você atingiu o limite de hoje. Tente de novo amanhã.",
    ],
    ["403", () => fail(403, "forbidden"), "Você não tem permissão para fazer isso."],
    ["500", () => fail(500), "Não deu para confirmar se o cadastro foi enviado. Toque de novo em Continuar; se chegar mais de um código, use os últimos."],
    ["no network", () => HttpResponse.error(), "Não deu para confirmar se o cadastro foi enviado. Verifique sua conexão e toque de novo em Continuar; se chegar mais de um código, use os últimos."],
  ])("shows %s in the form alert, focused, and keeps the values", async (_, response, message) => {
    server.use(http.post(urls.signUps, response));
    await openForm();
    await fill();
    await submit();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert.parentElement).toHaveFocus();
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    expect(screen.getByRole("button", { name: "Continuar" })).toHaveAttribute("aria-disabled", "false");
  });

  it.each([
    ["terms", terms, "Os termos mudaram. Atualize a página, leia de novo e aceite."],
    ["marketing_consent", marketing, "O texto desta autorização mudou. Atualize a página e leia de novo."],
  ])("says on %s that its text changed", async (field, checkbox, message) => {
    server.use(http.post(urls.signUps, () => fail(422, "validation_error", field, message)));
    await openForm();
    await fill();
    await submit();
    await waitFor(() => expect(checkbox()).toHaveAccessibleDescription(expect.stringContaining(message)));
    expect(checkbox()).toHaveFocus();
  });

  it("sends nothing when the version in force is not the one on the page", async () => {
    server.use(termsInForce("9.9"));
    const bodies = acceptSignUp();
    await openForm();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Os termos mudaram. Recarregue a página, leia de novo e aceite. Você vai precisar preencher de novo.",
    );
    expect(alert.parentElement).not.toHaveFocus();
    await fill();
    await submit();
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    expect(bodies).toHaveLength(0);
    expect(push).not.toHaveBeenCalled();
  });

  it("waits for the version in force before sending", async () => {
    let answer = () => {};
    const wait = new Promise<void>((resolve) => (answer = resolve));
    let reads = 0;
    server.use(
      http.get(urls.terms, async () => {
        reads++;
        await wait;
        return HttpResponse.json({ data: { version: current.number } });
      }),
    );
    const bodies = acceptSignUp();
    await openForm();
    await fill();
    await submit();
    expect(await screen.findByRole("button", { name: "Enviando…" })).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
    answer();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: current.number })]));
    expect(reads).toBe(1);
  });

  it.each([
    ["500", () => fail(500)],
    ["no network", () => HttpResponse.error()],
  ])("offers to read the version again after %s, sends nothing and keeps the values", async (_, response) => {
    server.use(http.get(urls.terms, response));
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível conferir a versão dos termos.");
    await fill();
    await submit();
    await waitFor(() => expect(screen.getByRole("alert").parentElement).toHaveFocus());
    expect(bodies).toHaveLength(0);
    expect(screen.getByRole("link", { name: /^Termos de uso/ })).toHaveAttribute("href", "/termos");

    server.use(termsInForce(current.number));
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(terms()).toHaveFocus());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(terms()).toBeChecked();
    expect(screen.getByLabelText("Nome completo")).toHaveValue(" Ana Exemplo ");
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    await submit();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: current.number })]));
  });

  it("moves to the notice, not to the box, when the version read again is another one", async () => {
    server.use(http.get(urls.terms, () => fail(500)));
    renderPage(<SignUpPage />);
    const retry = await screen.findByRole("button", { name: "Tentar novamente" });
    server.use(termsInForce("9.9"));
    await userEvent.click(retry);
    const alert = await screen.findByText(/^Os termos mudaram/);
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(terms()).not.toHaveFocus();
  });

  const next = { number: "1.0", effectiveOn: "2027-01-15", changes: ["Mudança"] };

  it("follows the version in force, and not the newest one published", async () => {
    legalVersions.unshift(next);
    const bodies = acceptSignUp();
    await openForm();
    expect(await screen.findByText(versionText(current))).toBeInTheDocument();
    await fill();
    await submit();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: current.number })]));
  });

  const readLate = "Só agora foi possível conferir a versão dos termos. Leia esta versão e aceite. O que você digitou continua aqui.";

  it("asks again when the box was ticked before the version was read, and the site has more than one", async () => {
    legalVersions.unshift(next);
    server.use(http.get(urls.terms, () => fail(500)));
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
    const retry = await screen.findByRole("button", { name: "Tentar novamente" });
    await fill();
    server.use(termsInForce(next.number));
    await userEvent.click(retry);
    const alert = await screen.findByText(readLate);
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(terms()).not.toBeChecked();
    await submit();
    expect(bodies).toHaveLength(0);
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    await userEvent.click(terms());
    expect(screen.queryByText(readLate)).not.toBeInTheDocument();
    await submit();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: next.number })]));
  });

  it("sends nothing when the version only comes with the sending, and the site has more than one", async () => {
    legalVersions.unshift(next);
    let answer = () => {};
    const wait = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get(urls.terms, async () => {
        await wait;
        return HttpResponse.json({ data: { version: current.number } });
      }),
    );
    const bodies = acceptSignUp();
    await openForm();
    await fill();
    await submit();
    answer();
    const alert = await screen.findByText(readLate);
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(terms()).not.toBeChecked();
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeEnabled();
    expect(bodies).toHaveLength(0);
  });

  it("asks again, and keeps the values, when the next version starts with the page open", async () => {
    legalVersions.unshift(next);
    const bodies: unknown[] = [];
    let inForce = current.number;
    server.use(
      http.get(urls.terms, () => HttpResponse.json({ data: { version: inForce } })),
      http.post(urls.signUps, async ({ request }) => {
        const body = (await request.json()) as { terms_version: string };
        bodies.push(body.terms_version);
        inForce = next.number;
        return body.terms_version === inForce ? ok(signUp(), 201) : fail(422, "validation", "terms", "Os termos mudaram.");
      }),
    );
    await openForm();
    await screen.findByText(versionText(current));
    await fill();
    await submit();
    const alert = await screen.findByText("Os termos mudaram. Leia de novo e aceite. O que você digitou continua aqui.");
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.getByText(versionText(next))).toBeInTheDocument();
    expect(terms()).not.toBeChecked();
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    await submit();
    expect(bodies).toEqual([current.number]);
    await userEvent.click(terms());
    expect(terms()).toBeChecked();
    await submit();
    await waitFor(() => expect(push).toHaveBeenCalledWith("/cadastro/verificacao"));
    expect(bodies).toEqual([current.number, next.number]);
  });

  it("ignores a second submit while sending", async () => {
    let calls = 0;
    let finish = () => {};
    const wait = new Promise<void>((resolve) => (finish = resolve));
    server.use(
      http.post(urls.signUps, async () => {
        calls++;
        await wait;
        return ok(signUp(), 201);
      }),
    );
    await openForm();
    await fill();
    await submit();
    await userEvent.click(await screen.findByRole("button", { name: "Enviando…" }));
    finish();
    await waitFor(() => expect(push).toHaveBeenCalledOnce());
    expect(calls).toBe(1);
  });

  it("leaves whoever already left the page where they are, and offers to continue on the way back", async () => {
    let finish = () => {};
    const held = new Promise<void>((resolve) => (finish = resolve));
    const asked = vi.fn();
    server.use(
      http.post(urls.signUps, async () => {
        asked();
        await held;
        server.use(http.get(urls.current, () => ok(signUp())));
        return ok(signUp(), 201);
      }),
    );
    renderPage(<PageLeftBehind><SignUpPage /></PageLeftBehind>);
    await screen.findByLabelText("Nome completo");
    await fill();
    await submit();
    await waitFor(() => expect(asked).toHaveBeenCalledOnce());
    await hidePage(true);
    finish();
    await hidePage(false);
    expect(await screen.findByRole("link", { name: "Continuar de onde parei" })).toHaveAttribute("href", "/cadastro/verificacao");
    expect(push).not.toHaveBeenCalled();
  });

  it("offers to continue a sign-up in progress and keeps the form usable", async () => {
    server.use(http.get(urls.current, () => ok(signUp())));
    await openForm();
    expect(await screen.findByText("Você tem um cadastro em andamento.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Continuar de onde parei" })).toHaveAttribute("href", "/cadastro/verificacao");
    expect(screen.getByLabelText("Nome completo")).toBeEnabled();
    expect(screen.getByLabelText("E-mail")).toHaveValue("");
  });

  it("sends a signed-in person to the app", async () => {
    server.use(signedIn());
    await openForm();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });

  const closedTitle = "O cadastro está fechado no momento";

  it("says that sign-up is closed and offers to sign in", async () => {
    vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
    server.use(...access(false, 404));
    renderPage(<SignUpPage />);
    expect(await screen.findByRole("heading", { level: 1, name: closedTitle })).toBeInTheDocument();
    expect(screen.getByText(/^O Imobflix é um sistema para corretores/)).toHaveTextContent(
      "Por enquanto, só se cadastra quem recebe um convite de quem já usa.",
    );
    expect(screen.getByText("Recebeu um convite? Abra o link do e-mail neste navegador.")).toBeInTheDocument();
    expect(screen.getByText(/^Dúvidas\?/)).toHaveTextContent("Escreva para suporte@exemplo.com.");
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar");
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByText("Você tem um cadastro em andamento.")).not.toBeInTheDocument();
  });

  it("lets who already started go on while it is closed", async () => {
    server.use(...access(false, 404), http.get(urls.current, () => ok(signUp())));
    renderPage(<SignUpPage />);
    expect(await screen.findByRole("heading", { name: closedTitle })).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Continuar de onde parei" })).toHaveAttribute(
      "href",
      "/cadastro/verificacao",
    );
  });

  it("asks who was invited for the same e-mail, and only while it is closed", async () => {
    server.use(...access(false, 200));
    const { unmount } = renderPage(<SignUpPage />);
    expect(await screen.findByLabelText("E-mail")).toHaveAccessibleDescription("Use o e-mail que recebeu o convite.");
    unmount();
    server.use(...access(true, 200));
    await openForm();
    expect(screen.queryByText("Use o e-mail que recebeu o convite.")).not.toBeInTheDocument();
  });

  it("never shows the form while it waits for the answers", async () => {
    let answer = () => {};
    const wait = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get(urls.signUps, async () => {
        await wait;
        return HttpResponse.json({ data: { open: false } });
      }),
    );
    renderPage(<SignUpPage />);
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    answer();
    expect(await screen.findByRole("heading", { name: closedTitle })).toBeInTheDocument();
  });

  it.each([
    ["whether it is open", () => server.use(http.get(urls.signUps, () => fail(500)))],
    ["whether there is an invitation", () => server.use(...access(false, 500))],
    ["anything, without a network", () => server.use(http.get(urls.signUps, () => HttpResponse.error()))],
  ])("shows the form when it cannot tell %s", async (_, given) => {
    given();
    await openForm();
    expect(screen.queryByText(closedTitle)).not.toBeInTheDocument();
  });

  it.each([500, 429])("keeps what was typed on coming back to the tab after a %i", async (status) => {
    let asked = 0;
    server.use(
      http.get(urls.signUps, () => {
        asked += 1;
        return fail(status);
      }),
    );
    await openForm();
    await userEvent.type(screen.getByLabelText("Nome completo"), "Ana Exemplo");
    await userEvent.type(screen.getByLabelText("Senha"), "senhalonga1!");
    const name = screen.getByLabelText("Nome completo");
    await act(async () => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
      onlineManager.setOnline(false);
      onlineManager.setOnline(true);
      await new Promise((resolve) => setTimeout(resolve, 100));
    });
    focusManager.setFocused(undefined);
    expect(name).toBeInTheDocument();
    expect(name).toHaveValue("Ana Exemplo");
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    expect(asked).toBe(1);
  });

  it("shows the form after 5 seconds without an answer", async () => {
    // Only this limit runs out: the longer one of every request stays, and must not take its place.
    const fiveSeconds = new AbortController();
    const start = AbortSignal.timeout.bind(AbortSignal);
    const limit = vi
      .spyOn(AbortSignal, "timeout")
      .mockImplementation((time) => (time === 5_000 ? fiveSeconds.signal : start(time)));
    server.use(
      http.get(urls.signUps, () => {
        fiveSeconds.abort();
        return new Promise<never>(() => {});
      }),
    );
    await openForm();
    limit.mockRestore();
  });

  it("shows the message of the server when it closed meanwhile, and keeps the values", async () => {
    const message = "O cadastro está fechado no momento. Se você recebeu um convite, abra o link do e-mail neste navegador.";
    server.use(http.post(urls.signUps, () => fail(403, "sign_up_closed", null, message)));
    await openForm();
    await fill();
    await submit();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByLabelText("Nome completo")).toHaveValue(" Ana Exemplo ");
  });
});
