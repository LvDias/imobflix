import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { CreateWorkspacePage } from "./create-workspace-page";
import { fail, renderPage, signedIn, signedOut } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));
vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

const create = (respond: (body: unknown) => Response) =>
  http.post("*/api/workspaces", async ({ request }) => respond(await request.json()));
const button = () => screen.getByRole("button", { name: "Criar conta" });

async function openForm() {
  renderPage(<CreateWorkspacePage />);
  await waitFor(() => expect(screen.getByLabelText("Nome da conta")).toBeEnabled());
}

beforeEach(() => server.use(signedIn()));
afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("CreateWorkspacePage", () => {
  it("starts with the person's name and CPF, creates the workspace and goes to the profile", async () => {
    let sent: unknown;
    server.use(create((body) => {
      sent = body;
      return HttpResponse.json({ data: { id: "conta", name: "Ana Exemplo" } }, { status: 201 });
    }));
    await openForm();
    expect(screen.getByLabelText("Nome da conta")).toHaveValue("Ana Exemplo");
    expect(screen.getByRole("group", { name: "Titular da conta" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Pessoa física (CPF)" })).toBeChecked();
    expect(screen.getByLabelText("CPF")).toHaveAccessibleDescription(/^Usamos o documento para identificar o titular/);
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith(
        "/configuracoes/perfil?etapa=identificacao",
        "Conta criada. Agora complete seu perfil.",
      ),
    );
    expect(sent).toEqual({ name: "Ana Exemplo", document_type: "cpf", document: "529.982.247-25" });
    expect(screen.getByRole("button", { name: "Criando…" })).toHaveAttribute("aria-disabled", "true");
  });

  it("clears the document and its error when the type changes, and keeps focus on the radio", async () => {
    let sent: unknown;
    server.use(create((body) => {
      sent = body;
      return HttpResponse.json({ data: { id: "conta", name: "Ana Exemplo" } }, { status: 201 });
    }));
    await openForm();
    await userEvent.type(screen.getByLabelText("CPF"), "123");
    await userEvent.click(button());
    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeInTheDocument();
    expect(screen.getByLabelText("CPF")).toHaveFocus();
    const company = screen.getByRole("radio", { name: "Pessoa jurídica (CNPJ)" });
    await userEvent.click(company);
    expect(company).toHaveFocus();
    expect(screen.getByLabelText("CNPJ")).toHaveValue("");
    expect(screen.getByLabelText("CNPJ")).toBeValid();
    await userEvent.type(screen.getByLabelText("CNPJ"), "12abc34501de35{Enter}");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(sent).toEqual({ name: "Ana Exemplo", document_type: "cnpj", document: "12.ABC.345/01DE-35" });
  });

  it.each([
    ["  ", "Informe um nome para a conta."],
    ["a".repeat(81), "Use no máximo 80 caracteres."],
    ["www.exemplo.com", "O nome não pode ter links nem e-mails."],
  ])("refuses the name %j together with a wrong document", async (name, message) => {
    await openForm();
    const field = screen.getByLabelText("Nome da conta");
    await userEvent.clear(field);
    await userEvent.type(field, name);
    await userEvent.click(button());
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByText("CPF inválido. Confira os números.")).toBeInTheDocument();
    expect(field).toHaveFocus();
  });

  it("shows a document that cannot be used on the field, with the support contact", async () => {
    vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
    server.use(create(() => fail(422, "document", "Não foi possível usar este documento. Fale com o suporte.")));
    await openForm();
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    expect(await screen.findByRole("link", { name: "suporte" })).toHaveAttribute("href", "mailto:suporte@exemplo.com");
    expect(screen.getByLabelText("CPF")).toHaveAccessibleDescription(
      /^Não foi possível usar este documento\. Fale com o suporte\./,
    );
    expect(screen.getByLabelText("CPF")).toHaveFocus();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    vi.unstubAllEnvs();
  });

  it.each([
    [fail(500), "Não foi possível concluir. Verifique sua conexão e tente de novo."],
    [
      fail(429, null, "Você atingiu o limite de hoje. Tente de novo amanhã.", "daily_limit_reached", 3600),
      "Você atingiu o limite de hoje. Tente de novo amanhã.",
    ],
  ])("keeps what was typed after a failure (%#)", async (response, message) => {
    server.use(create(() => response));
    await openForm();
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByLabelText("CPF")).toHaveValue("529.982.247-25");
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("goes to the workspace when the person already takes part in one", async () => {
    server.use(create(() => fail(409)));
    await openForm();
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/", { warning: "Você já participa de uma conta." }),
    );
  });

  it("leaves right away with a workspace, or without a session", async () => {
    server.use(signedIn({ id: "conta", role: "owner", permissions: [] }));
    const { unmount } = renderPage(<CreateWorkspacePage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    expect(screen.getByLabelText("Nome da conta")).toBeDisabled();
    unmount();
    server.use(signedOut());
    renderPage(<CreateWorkspacePage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?voltar=%2Fcriar-conta"));
  });

  it("offers a way out", async () => {
    server.use(http.post("*/api/sign-out", () => new HttpResponse(null, { status: 204 })));
    await openForm();
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar"));
  });
});

describe("with agencies on", () => {
  const kind = (name: string) => screen.getByRole("radio", { name: new RegExp(`^${name}`) });
  const nameField = () => screen.getByLabelText("Nome da conta");
  let sent: unknown[];

  async function openChoice() {
    renderPage(<CreateWorkspacePage />);
    await waitFor(() => expect(kind("Imobiliária")).toBeEnabled());
  }

  beforeEach(() => {
    sent = [];
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace: null, agency_creation_enabled: true } }),
      ),
      create((body) => {
        sent.push(body);
        return HttpResponse.json({ data: { id: "conta", name: "Conta" } }, { status: 201 });
      }),
    );
  });

  it("asks for the kind first, with nothing chosen", async () => {
    await openChoice();
    expect(screen.getByRole("radiogroup", { name: "Tipo da conta" })).toHaveAccessibleDescription(
      "Não dá para mudar o tipo depois.",
    );
    expect(kind("Corretor individual")).not.toBeChecked();
    expect(kind("Imobiliária")).not.toBeChecked();
    expect(screen.queryByLabelText("Nome da conta")).not.toBeInTheDocument();
    await userEvent.click(button());
    expect(await screen.findByText("Escolha o tipo da conta.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(kind("Corretor individual"));
    expect(screen.queryByText("Escolha o tipo da conta.")).not.toBeInTheDocument();
    expect(nameField()).toBeValid();
    expect(screen.getByLabelText("CPF")).toBeValid();
  });

  it("creates an individual account with a CPF", async () => {
    await openChoice();
    await userEvent.click(kind("Corretor individual"));
    expect(nameField()).toHaveValue("Ana Exemplo");
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent).toEqual([
      { kind: "individual", name: "Ana Exemplo", document_type: "cpf", document: "529.982.247-25" },
    ]);
  });

  it("creates an agency only with a CNPJ and a name of its own", async () => {
    await openChoice();
    await userEvent.click(kind("Imobiliária"));
    expect(screen.queryByRole("group", { name: "Titular da conta" })).not.toBeInTheDocument();
    expect(nameField()).toHaveValue("");
    expect(screen.getByLabelText("CNPJ")).toHaveAccessibleDescription(/^Usamos o CNPJ para identificar a imobiliária/);
    await userEvent.type(nameField(), "Imobiliária Exemplo");
    await userEvent.type(screen.getByLabelText("CNPJ"), "11222333000181{Enter}");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent).toEqual([
      { kind: "agency", name: "Imobiliária Exemplo", document_type: "cnpj", document: "11.222.333/0001-81" },
    ]);
  });

  it("keeps a typed name when the kind changes, and drops a CPF", async () => {
    await openChoice();
    await userEvent.click(kind("Corretor individual"));
    await userEvent.type(nameField(), " Imóveis");
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725");
    await userEvent.click(kind("Imobiliária"));
    expect(nameField()).toHaveValue("Ana Exemplo Imóveis");
    expect(screen.getByLabelText("CNPJ")).toHaveValue("");
  });

  it("goes back to the name of the person and a CPF when nothing was typed for the agency", async () => {
    await openChoice();
    await userEvent.click(kind("Imobiliária"));
    await userEvent.click(button());
    expect(await screen.findByText("Informe um nome para a conta.")).toBeInTheDocument();
    await userEvent.click(kind("Corretor individual"));
    expect(nameField()).toHaveValue("Ana Exemplo");
    expect(nameField()).toBeValid();
    expect(screen.getByLabelText("CPF")).toBeValid();
  });

  it("keeps a typed CNPJ when the kind changes to individual", async () => {
    await openChoice();
    await userEvent.click(kind("Imobiliária"));
    await userEvent.type(screen.getByLabelText("CNPJ"), "11222333000181");
    await userEvent.click(kind("Corretor individual"));
    expect(screen.getByLabelText("CNPJ")).toHaveValue("11.222.333/0001-81");
  });

  it("says so when agencies were turned off meanwhile, and lets the person choose again", async () => {
    let reads = 0;
    server.use(
      http.get("*/api/me", () => {
        reads += 1;
        const data = { id: "ana", name: "Ana Exemplo", workspace: null, agency_creation_enabled: reads === 1 };
        return HttpResponse.json({ data });
      }),
      create((body) => {
        sent.push(body);
        return (body as { kind: string }).kind === "agency"
          ? fail(403, null, "Erro", "agency_unavailable")
          : HttpResponse.json({ data: { id: "conta", name: "Conta" } }, { status: 201 });
      }),
    );
    await openChoice();
    await userEvent.click(kind("Imobiliária"));
    await userEvent.type(nameField(), "Imobiliária Exemplo");
    await userEvent.type(screen.getByLabelText("CNPJ"), "11222333000181{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Ainda não é possível criar conta de imobiliária.");
    expect(nameField()).toHaveValue("Imobiliária Exemplo");
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    expect(kind("Imobiliária")).toBeChecked();
    await userEvent.click(kind("Corretor individual"));
    await userEvent.click(button());
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toMatchObject({ kind: "individual", document_type: "cnpj" });
  });
});

it("asks nothing about the kind with agencies off", async () => {
  await openForm();
  expect(screen.queryByText("Tipo da conta")).not.toBeInTheDocument();
  expect(screen.queryByText("Imobiliária")).not.toBeInTheDocument();
});
