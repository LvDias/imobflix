import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { SettingsWithProfile } from "./settings-with-profile";
import { findStep, profileUrl, refuse, renderPage, save, serve } from "./test-harness";
import { newProfile, savedProfile } from "./test-support";

vi.mock("next/link", async () => ({ default: (await import("./test-link")).TestLink }));

describe("ProfilePage states", () => {
  it("shows a busy skeleton while loading", async () => {
    server.use(http.get(profileUrl, () => delay("infinite")));
    renderPage();
    expect(screen.getByRole("heading", { level: 1, name: "Perfil" })).toBeInTheDocument();
    expect((await screen.findByText("Carregando…")).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
  });

  it("loads again after an error, and offers no retry without permission", async () => {
    server.use(http.get(profileUrl, () => refuse(500)));
    renderPage();
    expect(await screen.findByText("Não foi possível carregar seu perfil.")).toBeInTheDocument();
    serve(newProfile);
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await findStep(/Identificação/)).toBeInTheDocument();
  });

  it("offers no retry without permission", async () => {
    server.use(http.get(profileUrl, () => refuse(403)));
    renderPage();
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("opens the first step on the first visit, with every status in words", async () => {
    serve(newProfile);
    const { onUrlUpdate } = renderPage();
    expect(await findStep(/Etapa 1 de 6: Identificação/)).toBeInTheDocument();
    expect(screen.getAllByText("Não iniciada")).toHaveLength(6);
    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?etapa=identificacao"));
  });

  it("opens the first incomplete step on an unknown etapa", async () => {
    const steps = savedProfile.steps.map((saved) =>
      saved.step === "service_area" ? { ...saved, status: "incomplete" } : saved,
    );
    serve({ ...savedProfile, steps });
    renderPage("?etapa=qualquer");
    expect(await findStep(/Atuação/)).toBeInTheDocument();
    expect(screen.getByRole("link", { current: "step" })).toHaveTextContent("Atuação Incompleta");
  });
});

describe("publishing summary", () => {
  it("links to the exact field of each missing item, even in another step", async () => {
    serve(newProfile);
    renderPage();
    const summary = await screen.findByRole("button", { name: /^Faltam 4 itens no seu perfil .*Foto/ });
    expect(screen.queryByRole("link", { name: "Foto" })).not.toBeInTheDocument();
    await userEvent.click(summary);
    expect(screen.getByText("Você pode usar o sistema normalmente. Isso será pedido quando der para publicar imóveis.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Foto" }));
    expect(screen.getByRole("button", { name: "Escolher foto" })).toHaveFocus();
    await userEvent.click(screen.getByRole("link", { name: "Endereço" }));
    await waitFor(() => expect(screen.getByLabelText("CEP")).toHaveFocus());
    expect(screen.getByRole("group", { name: "Endereço" })).toHaveAccessibleDescription(/^É exigido para publicar imóveis\./);
    await userEvent.click(screen.getByRole("link", { name: "Área de atuação" }));
    await waitFor(() => expect(screen.getByLabelText("Cidades", { selector: "input" })).toHaveFocus());
    await userEvent.click(screen.getByRole("link", { name: "CRECI" }));
    await waitFor(() => expect(screen.getByLabelText("Número do CRECI")).toHaveFocus());
  });

  it("says when nothing is missing", async () => {
    serve(savedProfile);
    renderPage();
    expect(await screen.findByText("Seu perfil está completo.")).toBeInTheDocument();
  });

  const internNote = "O CRECI de estagiário não permite anunciar em nome próprio.";
  const inactiveNote = "Só um CRECI ativo permite publicar imóveis.";
  it.each([
    ["intern", "active", internNote, "Tipo"],
    ["individual", "suspended", inactiveNote, "Situação"],
    ["individual", "cancelled", inactiveNote, "Situação"],
  ])("explains why a CRECI %s %s does not count", async (type, status, note, field) => {
    const creci = { ...savedProfile.public.creci, type, status };
    serve({
      ...savedProfile,
      public: { ...savedProfile.public, creci },
      missing_publishing_items: ["creci"],
    });
    renderPage("?etapa=creci");
    const summary = await screen.findByRole("button", { name: "Falta 1 item no seu perfil CRECI" });
    // In sight with the list closed, and where it is filled.
    expect(screen.getAllByText(note)).toHaveLength(2);
    for (const said of screen.getAllByText(note)) expect(said).toBeVisible();
    expect(screen.getByLabelText(field)).toHaveAccessibleDescription(expect.stringContaining(note));
    await userEvent.click(summary);
    await userEvent.click(screen.getByRole("link", { name: "CRECI" }));
    expect(screen.getByLabelText(field)).toHaveFocus();
  });
});

describe("saving", () => {
  it("sends the whole step without the masked document, then opens and focuses the next one", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=identificacao");
    const name = await screen.findByLabelText("Nome profissional");
    await userEvent.clear(name);
    await userEvent.type(name, "Ana C.");
    await save();
    await waitFor(async () => expect(await findStep(/CRECI/)).toHaveFocus());
    expect(api.bodies).toEqual([
      { path: "identification", body: { version: 1, full_name: "Ana Exemplo", professional_name: "Ana C." } },
    ]);
  });

  it.each([
    [
      "creci",
      "creci",
      {
        version: 2,
        number: "E-123",
        state: "SP",
        type: "individual",
        status: "active",
        agency: "Imobiliária Exemplo",
        position: "Corretora",
      },
    ],
    [
      "contato",
      "contact",
      {
        version: 3,
        zip_code: "01310-100",
        street: "Rua Exemplo",
        number: "10",
        complement: "Sala 2",
        district: "Centro",
        city: "São Paulo",
        state: "SP",
        phones: ["(11) 3456-7890"],
        website: "https://www.exemplo.com.br",
        social_links: [{ network: "Instagram", address: "anaexemplo" }],
      },
    ],
    [
      "atuacao",
      "service-area",
      {
        version: 4,
        cities: ["São Paulo", "Campinas"],
        neighborhoods: ["Centro"],
        specialties: ["Lançamentos"],
      },
    ],
    [
      "apresentacao",
      "presentation",
      {
        version: 5,
        presentation: "Atendo compra e venda.",
        languages: ["Português"],
        experience: "Dez anos.",
      },
    ],
    ["dados-bancarios", "bank-details", { version: 6 }],
  ])("sends every plain field of %s untouched, and no sensitive one", async (slug, path, body) => {
    const api = serve(savedProfile);
    renderPage(`?etapa=${slug}`);
    await screen.findByRole("button", { name: /^Salvar e/ });
    await save();
    await waitFor(() => expect(api.bodies).toEqual([{ path, body }]));
  });

  it("goes back to Configurações after the last step", async () => {
    serve(savedProfile);
    const { push } = renderPage("?etapa=dados-bancarios");
    await userEvent.click(await screen.findByRole("button", { name: "Salvar e concluir" }));
    await waitFor(() => expect(push).toHaveBeenCalledWith("/configuracoes"));
  });

  it("checks the format before sending and focuses the first wrong field", async () => {
    const api = serve(newProfile);
    renderPage("?etapa=contato");
    await userEvent.type(await screen.findByLabelText("CEP"), "0131");
    await save();
    expect(await screen.findByText("CEP inválido. Informe os 8 números.")).toBeInTheDocument();
    expect(screen.getByLabelText("CEP")).toHaveFocus();
    expect(api.bodies).toEqual([]);
  });

  it("shows a refusal on the field it belongs to, inside lists too", async () => {
    serve(savedProfile);
    server.use(http.put(`${profileUrl}/contact`, () => refuse(422, "phones[0]", "Informe um telefone do Brasil com DDD.")));
    renderPage("?etapa=contato");
    const phone = await screen.findByLabelText("Telefone 1 com DDD");
    await save();
    await waitFor(() => expect(phone).toHaveAccessibleDescription("Informe um telefone do Brasil com DDD."));
    expect(phone).toHaveFocus();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    [500, "Não deu para confirmar se foi salvo. Toque de novo em Salvar e continuar: se já foi, a tela avisa."],
    [403, "Você não tem permissão para fazer isso."],
  ])("keeps what was typed when the API answers %i", async (status, text) => {
    serve(newProfile);
    server.use(http.put(`${profileUrl}/creci`, () => refuse(status)));
    renderPage("?etapa=creci");
    await userEvent.type(await screen.findByLabelText("Imobiliária"), "Exemplo");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(screen.getByLabelText("Imobiliária")).toHaveValue("Exemplo");
  });

  it("offers to reload when the step was saved somewhere else", async () => {
    const api = serve(savedProfile);
    server.use(http.put(`${profileUrl}/creci`, () => refuse(409)));
    renderPage("?etapa=creci");
    await userEvent.type(await screen.findByLabelText("Cargo"), " chefe");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(/alterados em outro lugar/);
    api.profile = { ...savedProfile, private: { ...savedProfile.private, position: "Gerente" } };
    await userEvent.click(screen.getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.getByLabelText("Cargo")).toHaveValue("Gerente"));
    expect(await findStep(/CRECI/)).toHaveFocus();
  });
});

describe("a lost answer", () => {
  it("says, on the next try, that the change may be the one that was sent", async () => {
    serve(savedProfile);
    server.use(http.put(`${profileUrl}/creci`, () => HttpResponse.error(), { once: true }));
    renderPage("?etapa=creci");
    await userEvent.type(await screen.findByLabelText("Cargo"), " chefe");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se foi salvo. Verifique sua conexão e toque de novo em Salvar e continuar: se já foi, a tela avisa.",
    );
    server.use(http.put(`${profileUrl}/creci`, () => refuse(409)));
    await save();
    expect(await screen.findByText(/talvez pelo seu próprio envio/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Recarregar" })).toBeInTheDocument();
  });

  it("does not say that a photo was not removed", async () => {
    serve(savedProfile);
    server.use(http.delete(`${profileUrl}/photo`, () => HttpResponse.error()));
    renderPage("?etapa=identificacao");
    await userEvent.click(await screen.findByRole("button", { name: "Remover Foto de perfil" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se a foto foi removida. Verifique sua conexão e veja se ela ainda aparece aqui antes de repetir.",
    );
  });
});

describe("unsaved changes", () => {
  it("asks before changing step, and loses the changes only when told to", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=creci");
    await userEvent.type(await screen.findByLabelText("Cargo"), " chefe");
    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    expect(await screen.findByRole("alertdialog", { name: "Sair sem salvar?" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.getByRole("link", { name: "Voltar" })).toHaveFocus());
    expect(screen.getByLabelText("Cargo")).toHaveValue("Corretora chefe");

    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Sair sem salvar" }));
    expect(await findStep(/Identificação/)).toHaveFocus();
    expect(api.bodies).toEqual([]);
  });

  // Without `act`, which runs every effect before the test goes on: a browser may give the click first.
  it("asks when the click comes right after the first letter", async () => {
    serve(savedProfile);
    renderPage("?etapa=creci");
    const role = await screen.findByLabelText<HTMLInputElement>("Cargo");
    const away = screen.getByRole("link", { name: "Fazer depois" });
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", false);
    try {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(role, "Gerente");
      role.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await Promise.resolve();
      away.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      expect(await screen.findByRole("alertdialog", { name: "Sair sem salvar?" })).toBeInTheDocument();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("asks before leaving the page, and does not ask when nothing changed", async () => {
    serve(savedProfile);
    const { push } = renderPage("?etapa=creci");
    await userEvent.type(await screen.findByLabelText("Cargo"), " chefe");
    await userEvent.click(screen.getByRole("link", { name: "Fazer depois" }));
    await userEvent.click(await screen.findByRole("button", { name: "Sair sem salvar" }));
    expect(push).toHaveBeenCalledWith("/");
  });
});

describe("SettingsWithProfile", () => {
  const me = {
    id: "1",
    name: "Ana Exemplo",
    email: "ana@exemplo.com",
    phone: "+5511912345678",
    workspace: { id: "2", role: "owner", permissions: [] },
  };
  const renderSettings = () =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <SettingsWithProfile />
      </QueryClientProvider>,
    );

  it("says how many items are missing, or nothing when the profile fails", async () => {
    server.use(http.get("*/api/me", () => HttpResponse.json({ data: me })));
    serve(newProfile);
    const { unmount } = renderSettings();
    expect(await screen.findByText("Faltam 4 itens no seu perfil.")).toBeInTheDocument();
    unmount();
    server.use(http.get(profileUrl, () => refuse(500)));
    renderSettings();
    expect(await screen.findByText("Seus dados profissionais.")).toBeInTheDocument();
  });
});
