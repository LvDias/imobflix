import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { legalVersion, marketingConsentVersion } from "@/lib/legal";
import { replaceDocument } from "@/lib/session";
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

beforeEach(() => {
  push.mockReset();
  vi.mocked(replaceDocument).mockReset();
  saveSignUpDraft({ name: "", email: "", phone: "" });
  server.use(...signedOut(), http.get(urls.current, () => fail(401)), termsInForce(legalVersion.number));
});

const termsInForce = (version: string) => http.get(urls.terms, () => HttpResponse.json({ data: { version } }));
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
  it("starts with both checkboxes unticked and shows the version of the terms", () => {
    renderPage(<SignUpPage />);
    expect(terms()).not.toBeChecked();
    expect(marketing()).not.toBeChecked();
    expect(marketing()).toHaveAccessibleDescription("(opcional)");
    expect(screen.getByText(`Versão ${legalVersion.number}, de ${legalVersion.date}.`)).toBeInTheDocument();
  });

  it("opens the legal pages in a new tab without ticking the box", async () => {
    renderPage(<SignUpPage />);
    for (const [name, href] of [
      ["Termos de uso (abre em nova aba)", "/termos"],
      ["Política de privacidade (abre em nova aba)", "/privacidade"],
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
    renderPage(<SignUpPage />);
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
    renderPage(<SignUpPage />);
    await fill({ phone: "1132345678" });
    await submit();
    expect(screen.getByLabelText("Celular com DDD")).toBeInvalid();
    expect(bodies).toHaveLength(0);
  });

  it("sends the form with no marketing consent by default and opens the verification", async () => {
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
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
        terms_version: legalVersion.number,
        marketing_consent: false,
        marketing_consent_version: marketingConsentVersion,
      },
    ]);
  });

  it("sends the marketing consent when ticked", async () => {
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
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
    renderPage(<SignUpPage />);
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
    ["500", () => fail(500), "Não foi possível concluir. Verifique sua conexão e tente de novo."],
    ["no network", () => HttpResponse.error(), "Não foi possível concluir. Verifique sua conexão e tente de novo."],
  ])("shows %s in the form alert, focused, and keeps the values", async (_, response, message) => {
    server.use(http.post(urls.signUps, response));
    renderPage(<SignUpPage />);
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
    renderPage(<SignUpPage />);
    await fill();
    await submit();
    await waitFor(() => expect(checkbox()).toHaveAccessibleDescription(expect.stringContaining(message)));
    expect(checkbox()).toHaveFocus();
  });

  it("sends nothing when the version in force is not the one on the page", async () => {
    server.use(termsInForce("9.9"));
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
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
        return HttpResponse.json({ data: { version: legalVersion.number } });
      }),
    );
    const bodies = acceptSignUp();
    renderPage(<SignUpPage />);
    await fill();
    await submit();
    expect(await screen.findByRole("button", { name: "Enviando…" })).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
    answer();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: legalVersion.number })]));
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

    server.use(termsInForce(legalVersion.number));
    await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(terms()).toHaveFocus());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(terms()).toBeChecked();
    expect(screen.getByLabelText("Nome completo")).toHaveValue(" Ana Exemplo ");
    expect(screen.getByLabelText("Senha")).toHaveValue("senhalonga1!");
    await submit();
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ terms_version: legalVersion.number })]));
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
    renderPage(<SignUpPage />);
    await fill();
    await submit();
    await userEvent.click(await screen.findByRole("button", { name: "Enviando…" }));
    finish();
    await waitFor(() => expect(push).toHaveBeenCalledOnce());
    expect(calls).toBe(1);
  });

  it("offers to continue a sign-up in progress and keeps the form usable", async () => {
    server.use(http.get(urls.current, () => ok(signUp())));
    renderPage(<SignUpPage />);
    expect(await screen.findByText("Você tem um cadastro em andamento.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Continuar de onde parei" })).toHaveAttribute("href", "/cadastro/verificacao");
    expect(screen.getByLabelText("Nome completo")).toBeEnabled();
    expect(screen.getByLabelText("E-mail")).toHaveValue("");
  });

  it("sends a signed-in person to the app", async () => {
    server.use(signedIn());
    renderPage(<SignUpPage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });
});
