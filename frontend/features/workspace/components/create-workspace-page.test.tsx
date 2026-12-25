import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import type { components } from "@/lib/api/schema";
import { currentUserKey, replaceDocument, switchAccount } from "@/lib/session";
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
  switchAccount: vi.fn(),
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
  it("starts with the person's name and CPF, creates the workspace and goes to Início", async () => {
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
      expect(replaceDocument).toHaveBeenCalledWith("/", "Conta criada."),
    );
    expect(sent).toEqual({ name: "Ana Exemplo", document_type: "cpf", document: "529.982.247-25" });
    expect(screen.getByRole("button", { name: "Criando…" })).toHaveAttribute("aria-disabled", "true");
  });

  describe("who was invited and signed up in another browser", () => {
    const warning = /^Recebeu um convite\? Não crie outra conta/;
    const below = /^Recebeu um convite\? Abra o link/;
    const serveSignUp = (open: boolean) =>
      server.use(
        http.get("*/api/sign-ups", () => HttpResponse.json({ data: { open } })),
        http.get("*/api/opened-invitation", () => fail(404)),
      );

    it("is warned before the form, only once", async () => {
      serveSignUp(true);
      await openForm();
      const notice = await screen.findByText(warning);
      await waitFor(() => expect(notice).not.toHaveClass("invisible"));
      expect(notice.compareDocumentPosition(screen.getByLabelText("Nome da conta"))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
      expect(screen.queryByText(below)).not.toBeInTheDocument();
    });

    it("is not warned while sign-up is closed", async () => {
      serveSignUp(false);
      await openForm();
      await waitFor(() => expect(screen.queryByText(warning)).not.toBeInTheDocument());
      expect(screen.getByText(below)).toBeInTheDocument();
    });

    it("reads nothing about joining an account when invited only to create one", async () => {
      const asked = vi.fn(() => HttpResponse.json({ data: { open: true } }));
      server.use(http.get("*/api/sign-ups", asked));
      renderPage(<CreateWorkspacePage invited />);
      await waitFor(() => expect(screen.getByLabelText("Nome da conta")).toBeEnabled());
      expect(screen.queryByText(/^Recebeu um convite/)).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Sair" })).toBeInTheDocument();
      expect(asked).not.toHaveBeenCalled();
    });

    it("is not warned with an account already, and sign-up is not asked about", async () => {
      const asked = vi.fn(() => HttpResponse.json({ data: { open: true } }));
      const account = { id: "conta", role: "owner", permissions: [] };
      server.use(signedIn(account, [{ id: "conta", name: "Conta", role: "owner", kind: "agency", is_suspended: false }]), http.get("*/api/sign-ups", asked));
      renderPage(<CreateWorkspacePage kind="individual" />);
      await waitFor(() => expect(screen.getByLabelText("Nome da conta")).toBeEnabled());
      expect(screen.queryByText(warning)).not.toBeInTheDocument();
      expect(asked).not.toHaveBeenCalled();
    });
  });

  it("keeps the form when the terms become required, and says where to accept them", async () => {
    let answer = () => fail(403, null, "Erro", "terms_outdated");
    server.use(create(() => answer()));
    const client = createQueryClient();
    renderPage(<CreateWorkspacePage />, "", client);
    await waitFor(() => expect(screen.getByLabelText("Nome da conta")).toBeEnabled());
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725");
    const pending_terms = { version: "1.0", effective_on: "2027-01-15", outdated: true, owns_an_account: false };
    server.use(signedIn(null, undefined, pending_terms));
    await act(() => client.refetchQueries({ queryKey: currentUserKey }));
    await userEvent.click(button());
    expect((await screen.findByText("Nada foi salvo.")).closest("[data-terms-refusal]")).toHaveFocus();
    expect(screen.getByRole("link", { name: /Ver e aceitar/ })).toHaveAttribute("target", "_blank");
    expect(screen.getByLabelText("CPF")).toHaveValue("529.982.247-25");
    expect(replaceDocument).not.toHaveBeenCalled();
    answer = () => HttpResponse.json({ data: { id: "conta", name: "Ana Exemplo" } }, { status: 201 });
    await userEvent.click(button());
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/", "Conta criada."));
  });

  it("goes to the new terms when they were already required", async () => {
    const pending_terms = { version: "1.0", effective_on: "2027-01-15", outdated: true, owns_an_account: false };
    server.use(signedIn(null, undefined, pending_terms));
    window.history.replaceState(null, "", "/criar-conta");
    renderPage(<CreateWorkspacePage />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/novos-termos?voltar=%2Fcriar-conta"));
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
    [fail(500), "Não foi possível concluir. O problema é nosso, não da sua conexão. Tente de novo em alguns minutos."],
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

  it("goes to the start page when another tab has just created the account", async () => {
    server.use(create(() => fail(409)));
    await openForm();
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    await waitFor(() =>
      expect(replaceDocument).toHaveBeenCalledWith("/", {
        warning: "Você já é titular de uma conta individual. Cada pessoa pode ter só uma.",
      }),
    );
  });

  it("leaves right away with a workspace, or without a session", async () => {
    server.use(signedIn({ id: "conta", role: "owner", permissions: [] }));
    const { unmount } = renderPage(<CreateWorkspacePage waiting={<p>3 clientes esperam por você.</p>} />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    expect(screen.queryByText("3 clientes esperam por você.")).not.toBeInTheDocument();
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

  let departures_enabled: boolean;
  beforeEach(() => {
    departures_enabled = true;
    sent = [];
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({
          data: { id: "ana", name: "Ana Exemplo", workspace: null, agency_creation_enabled: true, departures_enabled },
        }),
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

  it("starts on the individual one for who comes from what waits after leaving an agency", async () => {
    renderPage(<CreateWorkspacePage kind="individual" waiting={<p>3 clientes esperam por você.</p>} />);
    await waitFor(() => expect(kind("Corretor individual")).toBeEnabled());
    expect(kind("Corretor individual")).toBeChecked();
    expect(kind("Corretor individual")).toHaveAccessibleDescription(
      "Os clientes e imóveis que esperam por você chegam só na conta individual.",
    );
    expect(nameField()).toHaveValue("Ana Exemplo");
    expect(screen.getByText("3 clientes esperam por você.")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725");
    await userEvent.click(button());
    await waitFor(() => expect(sent).toEqual([expect.objectContaining({ kind: "individual" })]));
  });

  it("chooses nothing and names nothing that waits while departures are turned off", async () => {
    departures_enabled = false;
    renderPage(<CreateWorkspacePage kind="individual" />);
    await waitFor(() => expect(kind("Corretor individual")).toBeEnabled());
    expect(kind("Corretor individual")).not.toBeChecked();
    expect(screen.queryByText(/esperam por você/)).not.toBeInTheDocument();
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

describe("another account", () => {
  type User = components["schemas"]["CurrentUserDto"];
  const own = { id: "conta-a", name: "Conta A", kind: "individual", role: "owner", is_suspended: false } as const;
  const agency = { id: "conta-b", name: "Imobiliária B", kind: "agency", role: "owner", is_suspended: false } as const;
  let me: User;
  let reads: number;

  beforeEach(() => {
    vi.mocked(switchAccount).mockReset();
    reads = 0;
    me = {
      id: "ana",
      name: "Ana Exemplo",
      email: "ana@exemplo.com",
      phone: "+5511912345678",
      agency_creation_enabled: true,
      departures_enabled: false,
      properties_enabled: false,
      can_register_properties: false,
      developments_enabled: false,
      rental_months_enabled: false,
      workspace: { id: own.id, role: "owner", permissions: [] },
      workspaces: [own],
    };
    server.use(
      http.get("*/api/me", () => {
        reads += 1;
        return HttpResponse.json({ data: me });
      }),
    );
  });

  async function createAgency() {
    renderPage(<CreateWorkspacePage kind="agency" />);
    await waitFor(() => expect(screen.getByLabelText("Nome da conta")).toBeEnabled());
    await userEvent.type(screen.getByLabelText("Nome da conta"), agency.name);
    await userEvent.type(screen.getByLabelText("CNPJ"), "11222333000181{Enter}");
  }

  it("creates it without asking for the kind, and offers to open it or to stay", async () => {
    let sent: unknown;
    server.use(create((body) => {
      sent = body;
      me = { ...me, workspaces: [own, agency] };
      return HttpResponse.json({ data: { id: agency.id, name: agency.name } }, { status: 201 });
    }));
    await createAgency();
    expect(await screen.findByRole("heading", { level: 1, name: "A conta está pronta" })).toHaveFocus();
    expect(sent).toEqual({
      name: agency.name,
      document_type: "cnpj",
      document: "11.222.333/0001-81",
      kind: "agency",
    });
    await waitFor(() => expect(reads).toBe(2));
    expect(screen.getByRole("button", { name: "Ficar na conta atual" })).toHaveAccessibleDescription(
      "Conta A Conta individual · Titular",
    );
    const open = screen.getByRole("button", { name: "Abrir a conta" });
    expect(open).toHaveAccessibleDescription("Imobiliária B Imobiliária · Titular");
    expect(replaceDocument).not.toHaveBeenCalled();
    expect(switchAccount).not.toHaveBeenCalled();
    vi.mocked(switchAccount).mockRejectedValueOnce(new Error("offline"));
    await userEvent.click(open);
    expect((await screen.findByText("Não foi possível trocar de conta. Tente de novo.")).closest("[tabindex]")).toHaveFocus();
    await userEvent.click(open);
    await waitFor(() => expect(switchAccount).toHaveBeenLastCalledWith(agency.id, undefined));
    expect(switchAccount).toHaveBeenCalledTimes(2);
  });

  it("keeps the form when the person is read again and may no longer create it", async () => {
    const { unmount } = renderPage(<CreateWorkspacePage kind="agency" />);
    await waitFor(() => expect(screen.getByLabelText("CNPJ")).toBeEnabled());
    me = { ...me, agency_creation_enabled: false };
    server.use(create(() => fail(403, null, "Erro", "agency_unavailable")));
    await userEvent.type(screen.getByLabelText("Nome da conta"), agency.name);
    await userEvent.type(screen.getByLabelText("CNPJ"), "11222333000181{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Ainda não é possível criar conta de imobiliária.");
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    expect(screen.getByLabelText("CNPJ")).toHaveValue("11.222.333/0001-81");
    expect(replaceDocument).not.toHaveBeenCalled();
    unmount();
  });

  it("says so when the document is that of the open account", async () => {
    me = { ...me, workspace: { id: agency.id, role: "owner", permissions: [] }, workspaces: [agency] };
    server.use(create(() => HttpResponse.json({ data: { id: agency.id, name: agency.name } }, { status: 201 })));
    await createAgency();
    expect(await screen.findByRole("heading", { level: 1, name: "Esta conta já é sua" })).toHaveFocus();
    expect(screen.getByText("Você já está em Imobiliária B.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Abrir a conta" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ir para o Início" }));
    expect(replaceDocument).toHaveBeenCalledWith("/");
  });

  it.each([
    [fail(409, null, "Erro", "conflict"), "Você já é titular de uma conta individual. Cada pessoa pode ter só uma."],
    [
      fail(409, null, "Você chegou ao limite de imobiliárias. Fale com o suporte.", "refused"),
      "Você chegou ao limite de imobiliárias. Fale com o suporte.",
    ],
  ])("keeps what was typed when refused (%#)", async (response, message) => {
    vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
    server.use(create(() => response));
    await createAgency();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(screen.queryAllByRole("link", { name: "suporte" })).toHaveLength(message.endsWith("suporte.") ? 1 : 0);
    expect(screen.getByLabelText("CNPJ")).toHaveValue("11.222.333/0001-81");
    expect(replaceDocument).not.toHaveBeenCalled();
    vi.unstubAllEnvs();
  });

  it.each([
    ["no kind", undefined, {}],
    ["an individual account for who owns one", "individual", {}],
    ["an agency while they are off", "agency", { agency_creation_enabled: false }],
    ["no active account", "agency", { workspace: null }],
  ] as const)("goes to the start page with %s", async (_, kind, changes) => {
    me = { ...me, ...changes };
    renderPage(<CreateWorkspacePage kind={kind} />);
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
  });

  it.each([
    ["creates one of their own when only taking part in a suspended account", "broker", true],
    ["leaves when owning the suspended account", "owner", false],
  ] as const)("%s", async (_, role, stays) => {
    const suspended = { ...agency, role, is_suspended: true };
    me = { ...me, workspace: { id: agency.id, role, permissions: [] }, workspaces: [suspended] };
    server.use(create(() => HttpResponse.json({ data: { id: own.id, name: own.name } }, { status: 201 })));
    renderPage(<CreateWorkspacePage kind="individual" />);
    if (!stays) return waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/"));
    await waitFor(() => expect(screen.getByLabelText("CPF")).toBeEnabled());
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "A conta está pronta" })).toHaveFocus();
    expect(screen.queryByRole("button", { name: "Ficar na conta atual" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Abrir a conta" }));
    await waitFor(() => expect(switchAccount).toHaveBeenLastCalledWith(own.id, undefined));
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it("ignores the kind in the address for who has no account", async () => {
    me = { ...me, workspace: null, workspaces: [], agency_creation_enabled: false };
    renderPage(<CreateWorkspacePage kind="agency" />);
    expect(await screen.findByRole("heading", { level: 1, name: "Falta só este passo" })).toBeInTheDocument();
    // Also with properties off, which this page does not know.
    expect(screen.queryByText(/imóveis/)).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("CPF")).toBeEnabled());
    expect(replaceDocument).not.toHaveBeenCalled();
  });
});
