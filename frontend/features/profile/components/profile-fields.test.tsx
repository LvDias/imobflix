import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http } from "msw";
import { describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { findStep, profileUrl, refuse, renderPage, save, serve } from "./test-harness";
import { newProfile, savedProfile } from "./test-support";

vi.mock("next/link", async () => ({ default: (await import("./test-link")).TestLink }));

describe("sensitive fields", () => {
  it("shows on request, says it is audited, hides again and never api.reveals by itself", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=identificacao");
    const group = await screen.findByRole("group", { name: "CPF" });
    expect(group).toHaveTextContent("•••.•••.•••-25");
    expect(within(group).getByText("terminado em 25")).toHaveClass("sr-only");
    expect(group).toHaveTextContent("Cada consulta fica registrada na auditoria.");
    expect(group).toHaveTextContent(
      "Identifica você como responsável pelos anúncios. Não aparece para o público.",
    );
    expect(api.reveals).toEqual([]);
    await userEvent.click(within(group).getByRole("button", { name: "Mostrar CPF" }));
    expect(await within(group).findByText("529.982.247-25")).toBeInTheDocument();
    await userEvent.click(within(group).getByRole("button", { name: "Ocultar CPF" }));
    expect(within(group).queryByText("529.982.247-25")).not.toBeInTheDocument();
    expect(api.reveals).toEqual(["document"]);
  });

  it("hides a revealed value after leaving the step", async () => {
    serve(savedProfile);
    renderPage("?etapa=identificacao");
    await userEvent.click(await screen.findByRole("button", { name: "Mostrar CPF" }));
    await screen.findByText("529.982.247-25");
    await userEvent.click(screen.getByRole("link", { name: /^CRECI/ }));
    await findStep(/CRECI/);
    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    await findStep(/Identificação/);
    expect(screen.queryByText("529.982.247-25")).not.toBeInTheDocument();
  });

  it("says when it could not show", async () => {
    serve(savedProfile);
    server.use(http.post(`${profileUrl}/reveals`, () => refuse(500)));
    renderPage("?etapa=identificacao");
    await userEvent.click(await screen.findByRole("button", { name: "Mostrar CPF" }));
    expect(await screen.findByText("Não foi possível mostrar. Tente de novo.")).toBeInTheDocument();
  });

  it("changes the document from an empty field, and cancel keeps the saved one", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=identificacao");
    await userEvent.click(await screen.findByRole("button", { name: "Alterar CPF" }));
    expect(screen.getByLabelText("CPF")).toHaveValue("");
    expect(screen.getByLabelText("CPF")).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: /^Cancelar/ }));
    expect(screen.getByRole("button", { name: "Alterar CPF" })).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Alterar CPF" }));
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa jurídica (CNPJ)" }));
    await userEvent.type(screen.getByLabelText("CNPJ"), "12abc34501de35");
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body.document).toEqual({ type: "cnpj", value: "12.ABC.345/01DE-35" });
  });

  it("deletes a saved value only when it is saved empty after Alterar", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=dados-bancarios");
    await userEvent.click(await screen.findByRole("button", { name: "Alterar Agência" }));
    expect(screen.getByText(/Se você salvar em branco, o dado atual será apagado/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Alterar Chave Pix (Celular)" }));
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body).toEqual({ version: 6, bank_branch: "", pix_key: null });
  });

  it("asks for the Pix key with the keyboard of its type", async () => {
    const api = serve(newProfile);
    renderPage("?etapa=dados-bancarios");
    const type = await screen.findByLabelText("Tipo de chave Pix");
    expect(screen.queryByLabelText("Chave Pix")).not.toBeInTheDocument();
    for (const [option, attribute, value] of [
      ["CPF", "inputmode", "numeric"],
      ["CNPJ", "inputmode", "text"],
      ["E-mail", "type", "email"],
      ["Celular", "type", "tel"],
      ["Chave aleatória", "type", "text"],
    ]) {
      await userEvent.selectOptions(type, option);
      expect(screen.getByLabelText("Chave Pix")).toHaveAttribute(attribute, value);
    }
    await userEvent.selectOptions(type, "Celular");
    await userEvent.type(screen.getByLabelText("Chave Pix"), "11912345678");
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body).toEqual({
      version: 0,
      bank_name: "",
      bank_branch: "",
      bank_account: "",
      bank_account_type: "",
      pix_key: { type: "phone", value: "(11) 91234-5678" },
    });
  });
});

describe("lists", () => {
  it("adds with Enter without submitting, refuses a repeated tag and removes", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=atuacao");
    const input = await screen.findByLabelText("Cidades", { selector: "input" });
    await userEvent.type(input, "Santos{Enter}");
    const list = screen.getByRole("list", { name: "Cidades" });
    expect(within(list).getByText("Santos")).toBeInTheDocument();
    expect(input).toHaveValue("");
    await userEvent.type(input, "santos{Enter}");
    expect(input).toHaveAccessibleDescription(expect.stringMatching(/santos já está na lista\./i));
    await userEvent.clear(input);
    await userEvent.click(screen.getByRole("button", { name: "Remover Campinas" }));
    expect(input).toHaveFocus();
    expect(screen.getByText("Campinas: item removido.")).toHaveAttribute("role", "status");
    expect(api.bodies).toEqual([]);
    await userEvent.type(input, "Osasco");
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body.cities).toEqual(["São Paulo", "Santos", "Osasco"]);
  });

  it("offers the cities of the list, with the states, and accepts one that is not there", async () => {
    const api = serve(newProfile);
    renderPage("?etapa=atuacao");
    const input = await screen.findByRole("combobox", { name: "Cidades" });
    await userEvent.type(input, "goian");
    await userEvent.click(await screen.findByRole("option", { name: "Goiânia GO" }));
    const list = screen.getByRole("list", { name: "Cidades" });
    expect(within(list).getByText("Goiânia")).toBeInTheDocument();
    expect(input).toHaveValue("");
    await userEvent.type(input, "Cidade Inventada{Enter}");
    // Another city has the same letters without the accent.
    await userEvent.type(input, "iporã");
    await screen.findByRole("option", { name: "Iporã PR" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar em Cidades" }));
    await userEvent.type(input, "Montenegro");
    await screen.findByRole("option", { name: "Montenegro RS" });
    await userEvent.type(input, "{Enter}");
    // Typed and not added: it is saved as the list writes it.
    await userEvent.type(input, "anapolis");
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body.cities).toEqual(["Goiânia", "Cidade Inventada", "Iporã", "Montenegro", "Anápolis"]);
  });

  it("chooses the common specialties by a touch and keeps the ones the person writes", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=atuacao");
    const releases = await screen.findByRole("button", { name: "Lançamentos" });
    expect(releases).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(releases);
    expect(releases).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(screen.getByRole("button", { name: "Locação" }));
    const other = screen.getByRole("textbox", { name: "Outra especialidade (opcional)" });
    await userEvent.type(other, "Imóveis de praia{Enter}");
    await userEvent.type(other, "alto padrao{Enter}");
    expect(screen.getByRole("button", { name: "Alto padrão" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.type(other, "locacao{Enter}");
    expect(other).toHaveAccessibleDescription("Locação já está na lista.");
    // Typed and not added, and already chosen: it goes once.
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(api.bodies[0].body.specialties).toEqual(["Locação", "Imóveis de praia", "Alto padrão"]);
  });

  it("focuses a new phone and goes back to the button after removing it", async () => {
    serve(newProfile);
    renderPage("?etapa=contato");
    const more = await screen.findByRole("button", { name: "Outros telefones, site e redes sociais (opcional)" });
    expect(more).toHaveAccessibleDescription("Nada ainda");
    await userEvent.click(more);
    const add = screen.getByRole("button", { name: "Adicionar telefone" });
    await userEvent.click(add);
    expect(screen.getByLabelText("Telefone 1 com DDD")).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Remover o telefone 1" }));
    expect(screen.queryByLabelText("Telefone 1 com DDD")).not.toBeInTheDocument();
    expect(add).toHaveFocus();
  });

  it("opens the row of the site by itself when what was typed there is wrong", async () => {
    const api = serve(newProfile);
    renderPage("?etapa=contato");
    const more = await screen.findByRole("button", { name: "Outros telefones, site e redes sociais (opcional)" });
    await userEvent.click(more);
    await userEvent.type(screen.getByRole("textbox", { name: "Site" }), "semponto");
    await userEvent.click(more);
    expect(more).toHaveAccessibleDescription("semponto");
    await userEvent.click(more);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar rede social" }));
    await userEvent.type(screen.getByLabelText("Endereço do perfil"), "anaexemplo");
    await userEvent.click(more);
    expect(more).toHaveAccessibleDescription("semponto · anaexemplo");
    await save();
    expect(await screen.findByRole("textbox", { name: "Site" })).toBeInvalid();
    expect(more).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Site" })).toHaveFocus());
    expect(api.bodies).toEqual([]);
  });
});

describe("photos", () => {
  const photo = (type: string, size = 4) =>
    new File([new Uint8Array(size)], "foto", { type });

  it.each([
    [photo("image/heic"), "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print."],
    [photo("application/pdf"), "Este arquivo não é uma imagem JPG, PNG ou WebP."],
    [photo("image/jpeg", 10 * 1024 * 1024 + 1), "A foto passa de 10 MB. Envie uma versão menor ou um print dela."],
  ])("refuses a wrong file before sending it", async (file, message) => {
    const api = serve(newProfile);
    renderPage();
    const input = await screen.findByLabelText("Foto de perfil", { selector: "input" });
    await userEvent.setup({ applyAccept: false }).upload(input, file);
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(api.bodies).toEqual([]);
  });

  it("keeps the CRECI card hidden until asked", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=creci");
    const button = await screen.findByRole("button", { name: "Ver foto" });
    expect(screen.queryByRole("img", { name: "Sua carteira do CRECI" })).not.toBeInTheDocument();
    await userEvent.click(button);
    expect(await screen.findByRole("img", { name: "Sua carteira do CRECI" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ocultar foto" }));
    expect(screen.queryByRole("img", { name: "Sua carteira do CRECI" })).not.toBeInTheDocument();
    expect(api.reveals).toEqual(["creci_card"]);
  });

  it("asks for the CRECI card again only when the person clicks", async () => {
    const api = serve(savedProfile);
    renderPage("?etapa=creci");
    await userEvent.click(await screen.findByRole("button", { name: "Ver foto" }));
    fireEvent.error(await screen.findByRole("img", { name: "Sua carteira do CRECI" }));
    expect(await screen.findByText("Não foi possível mostrar. Tente de novo.")).toBeInTheDocument();
    expect(api.reveals).toEqual(["creci_card"]);
    await userEvent.click(screen.getByRole("button", { name: "Ver foto" }));
    expect(await screen.findByRole("img", { name: "Sua carteira do CRECI" })).toBeInTheDocument();
    expect(screen.queryByText("Não foi possível mostrar. Tente de novo.")).not.toBeInTheDocument();
    expect(api.reveals).toHaveLength(2);
  });
});

describe("purpose and privacy", () => {
  it.each([
    ["creci", "Comprova o CRECI informado. Não aparece para o público."],
    ["contato", "É exigido para publicar imóveis. Não aparece nos anúncios."],
    ["contato", "Para contato sobre a sua conta. Não aparecem para o público."],
    [
      "dados-bancarios",
      "Para registrar onde você recebe suas comissões. Não fazemos cobranças nem transferências com esses dados.",
    ],
  ])("the step %s says what its data is for", async (slug, text) => {
    serve(newProfile);
    const { container } = renderPage(`?etapa=${slug}`);
    await screen.findByRole("button", { name: /^Salvar e/ });
    expect(container).toHaveTextContent(text);
    expect(container).not.toHaveTextContent(/nascimento/i);
  });

  it.each([
    ["identificacao", ["Público", "Privado"]],
    ["creci", ["Público", "Privado"]],
    ["contato", ["Privado"]],
    ["atuacao", ["Público"]],
    ["apresentacao", ["Público", "Privado"]],
    ["dados-bancarios", ["Privado"]],
  ])("the step %s marks each group as %o", async (slug, badges) => {
    serve(newProfile);
    renderPage(`?etapa=${slug}`);
    await screen.findByRole("button", { name: /^Salvar e/ });
    // A closed row is inside a group that is already marked.
    const headings = screen.getAllByRole("heading", { level: 3 }).filter((heading) => !heading.querySelector("button"));
    expect(headings.map((heading) => heading.lastElementChild?.textContent)).toEqual(badges);
  });
});

