import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { successOf } from "@/test/contract";
import { server } from "@/test/server";
import type { Invitation, Member } from "../api/use-people";
import { MembersPage } from "./members-page";
import { PeopleWatch } from "./people-watch";
import { dropNoticesWithData } from "@/components/shared/lasting-notice";
import { createQueryClient } from "@/components/shared/providers";
import { fail, renderPage, signedIn } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const ana: Member = {
  id: "m-ana",
  name: "Ana Exemplo",
  email: "ana@exemplo.com",
  role: "owner",
  finance_granted: false,
  is_current_user: true,
};
const bia: Member = { ...ana, id: "m-bia", name: "Bia Exemplo", email: "bia@exemplo.com", role: "broker", is_current_user: false };
const caio: Member = { ...bia, id: "m-caio", name: "Caio Exemplo", email: "caio@exemplo.com", role: "finance" };
const pending: Invitation = {
  id: "i-davi",
  email: "davi@exemplo.com",
  kind: "member",
  role: "assistant",
  expires_at: "2026-12-29T01:00:00Z",
  is_expired: false,
};
const financeInvitation: Invitation = { ...pending, id: "i-eva", email: "eva@exemplo.com", role: "finance", is_expired: true };

const manager = ["member:read", "member:write"];
const as = (role: string, permissions = manager) => signedIn({ id: "conta", role, permissions });

let members: Member[];
let invitations: Invitation[];

const page = (rows: unknown[], request: Request) =>
  HttpResponse.json({
    data: rows,
    meta: { page: Number(new URL(request.url).searchParams.get("page")), per_page: 20, total: rows.length },
  });

beforeEach(() => {
  members = [ana, bia, caio];
  invitations = [];
  server.use(
    as("owner"),
    http.get("*/api/members", ({ request }) => page(members, request)),
    http.get("*/api/invitations", ({ request }) => page(invitations, request)),
  );
});
afterEach(() => {
  toast.dismiss();
});

const people = () => screen.findByRole("table", { name: /^Pessoas na conta/ });
const invited = () => screen.findByRole("table", { name: /^Convites pendentes/ });
const manage = async (name: string) => {
  await userEvent.click(within(await people()).getByRole("button", { name: `Gerenciar ${name}` }));
  return screen.findByRole("dialog", { name });
};
const invite = async () => {
  await people();
  await userEvent.click(screen.getAllByRole("button", { name: "Convidar pessoa" })[0]);
  return screen.findByRole("dialog", { name: "Convidar pessoa" });
};
const radios = (sheet: HTMLElement) => within(sheet).getAllByRole("radio").map((radio) => radio.getAttribute("value"));

describe("lists", () => {
  it("shows a busy skeleton while loading", async () => {
    server.use(http.get("*/api/members", () => delay("infinite")));
    renderPage(<MembersPage />);
    expect((await screen.findByText("Carregando pessoas…")).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
  });

  it("shows people and pending invitations to the owner, and Gerenciar only where it applies", async () => {
    invitations = [pending, financeInvitation];
    renderPage(<MembersPage />);
    const table = await people();
    expect(within(table).getAllByRole("row").slice(1).map((row) => row.textContent)).toEqual([
      "Ana Exemplo · Vocêana@exemplo.comTitular",
      "Bia Exemplobia@exemplo.comCorretorGerenciar",
      "Caio Exemplocaio@exemplo.comFinanceiroGerenciar",
    ]);
    const list = await invited();
    expect(within(list).getByText("Expira em 28/12/2026")).toBeInTheDocument();
    expect(within(list).getByText("Expirado")).toBeInTheDocument();
    expect(within(list).getAllByRole("button", { name: /^Reenviar/ })).toHaveLength(2);
  });

  it.each(["broker", "finance", "assistant"])("gives the %s only names and roles", async (role) => {
    let asked = false;
    members = [
      { ...ana, email: null, is_current_user: false },
      { ...bia, email: null, is_current_user: true },
    ];
    server.use(
      as(role, ["member:read"]),
      http.get("*/api/invitations", () => {
        asked = true;
        return fail(403);
      }),
    );
    renderPage(<MembersPage />);
    const table = await people();
    expect(within(table).getAllByRole("columnheader").map((header) => header.textContent)).toEqual(["Nome", "Papel"]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText("Convites pendentes")).not.toBeInTheDocument();
    expect(asked).toBe(false);
  });

  it("shows the invitations right after the people, before the way out", async () => {
    invitations = [pending];
    renderPage(
      <MembersPage>
        <h2>Sair da imobiliária</h2>
      </MembersPage>,
    );
    await invited();
    const titles = screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(titles).toEqual(["Pessoas na conta", "Convites pendentes", "Sair da imobiliária"]);
  });

  it("invites the owner who is alone to bring help, with no invitations section", async () => {
    members = [ana];
    renderPage(<MembersPage />);
    expect(await screen.findByText("Só você por aqui")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Convidar pessoa" })).toHaveLength(2);
    expect(screen.queryByText("Convites pendentes")).not.toBeInTheDocument();
  });

  it("shows an error per list and recovers", async () => {
    let broken = true;
    server.use(http.get("*/api/invitations", ({ request }) => (broken ? fail(422) : page([pending], request))));
    renderPage(<MembersPage />);
    await people();
    const alert = await screen.findByRole("alert");
    broken = false;
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar novamente" }));
    expect(screen.getByRole("heading", { level: 2, name: "Convites pendentes" })).toHaveFocus();
    expect(await invited()).toBeInTheDocument();
  });

  it.each([
    ["brings them", [pending], "Convites pendentes"],
    ["finds nobody", [], "Pessoas na conta"],
  ])("keeps the invitations and the focus while a slow new try %s", async (_, found, focused) => {
    const { held, release } = heldRequest();
    let tries = 0;
    server.use(
      http.get("*/api/invitations", async ({ request }) => {
        tries += 1;
        if (tries === 1) return fail(422);
        await held;
        return page(found, request);
      }),
    );
    renderPage(<MembersPage />);
    await people();
    await userEvent.click(within(await screen.findByRole("alert")).getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(tries).toBe(2));
    const heading = screen.getByRole("heading", { level: 2, name: "Convites pendentes" });
    expect(heading).toHaveFocus();
    expect((await screen.findByText("Carregando…")).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
    release();
    await waitFor(() => expect(screen.queryByText("Carregando…")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: focused })).toHaveFocus());
    expect(heading.isConnected).toBe(found.length > 0);
  });

  it("shows access denied without retry on 403", async () => {
    server.use(http.get("*/api/members", () => fail(403)));
    renderPage(<MembersPage />);
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Acesso não permitido");
    expect(within(alert).queryByRole("button")).not.toBeInTheDocument();
  });

  it("pages each list on its own and comes back from a page that no longer exists", async () => {
    const asked: string[] = [];
    server.use(
      http.get("*/api/members", ({ request }) => {
        const wanted = Number(new URL(request.url).searchParams.get("page"));
        asked.push(String(wanted));
        return HttpResponse.json({ data: wanted <= 2 ? [bia] : [], meta: { page: wanted, per_page: 20, total: 21 } });
      }),
    );
    renderPage(<MembersPage />, "?pagina=9");
    expect(await screen.findByText("Página 2 de 2 · 21 registros")).toBeInTheDocument();
    expect(asked).toEqual(["9", "2"]);
    await userEvent.click(screen.getByRole("button", { name: /Anterior/ }));
    expect(screen.getByRole("heading", { level: 2, name: "Pessoas na conta" })).toHaveFocus();
    expect(await screen.findByText("Página 1 de 2 · 21 registros")).toBeInTheDocument();
  });
});

describe("invite", () => {
  it("asks for e-mail and role, sends and reloads the invitations", async () => {
    let sent: unknown;
    server.use(
      http.post("*/api/invitations", async ({ request }) => {
        sent = await request.json();
        invitations = [pending];
        return HttpResponse.json({ data: pending }, { status: 201 });
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await invite();
    expect(radios(sheet)).toEqual(["assistant", "finance", "broker", "admin", "own_account"]);
    for (const radio of within(sheet).getAllByRole("radio")) expect(radio).not.toBeChecked();
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    expect(await within(sheet).findByText("Escolha um papel.")).toBeInTheDocument();
    expect(within(sheet).getByLabelText("E-mail")).toHaveFocus();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    expect(await screen.findByText("Convite enviado para davi@exemplo.com.")).toBeInTheDocument();
    expect(sent).toEqual({ email: "davi@exemplo.com", kind: "member", role: "assistant" });
    expect(await invited()).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("never offers Financeiro to an administrator, nor resending a finance invitation", async () => {
    server.use(as("admin"));
    invitations = [pending, financeInvitation];
    renderPage(<MembersPage />);
    const list = await invited();
    expect(within(list).getAllByRole("button", { name: /^Reenviar/ })).toHaveLength(1);
    expect(within(list).getAllByRole("button", { name: /^Cancelar/ })).toHaveLength(2);
    expect(radios(await invite())).toEqual(["assistant", "broker", "admin", "own_account"]);
  });

  it("invites somebody only to create an account of their own, and says so in the list", async () => {
    let sent: unknown;
    server.use(
      http.post("*/api/invitations", async ({ request }) => {
        sent = await request.json();
        invitations = [{ ...pending, kind: "own_account", role: undefined, is_expired: true }];
        return HttpResponse.json({ data: invitations[0] }, { status: 201 });
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await invite();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Criar a própria conta/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    const list = await invited();
    expect(sent).toEqual({ email: "davi@exemplo.com", kind: "own_account" });
    expect(
      screen.getByText("Convite enviado para davi@exemplo.com. Avise a pessoa: o e-mail não diz quem convidou."),
    ).toBeInTheDocument();
    expect(within(list).getByText("Para criar conta")).toBeInTheDocument();
    expect(within(list).getByText("Expirado")).toBeInTheDocument();
    expect(within(list).getByText("Fica aqui até ser cancelado. Não sabemos avisar se já foi usado.")).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: /^Reenviar/ })).toBeInTheDocument();
  });

  it("does not offer an account of their own while the sign-up is closed for this account, and says why", async () => {
    const workspace = { id: "conta", role: "owner", permissions: manager };
    const user = { id: "ana", name: ana.name, email: ana.email, workspace, own_account_invitations_closed: true };
    server.use(http.get("*/api/me", () => HttpResponse.json({ data: user })));
    renderPage(<MembersPage />);
    const sheet = await invite();
    expect(radios(sheet)).toEqual(["assistant", "finance", "broker", "admin"]);
    expect(within(sheet).getByRole("radiogroup")).toHaveAccessibleDescription(
      "“Criar a própria conta” não aparece porque o cadastro está fechado e só algumas contas podem fazer esse convite.",
    );
  });

  it("says what the API answers when the choice was still on the screen", async () => {
    const message = "Com o cadastro fechado, esta conta não convida alguém para criar a própria conta.";
    server.use(http.post("*/api/invitations", () => fail(422, "kind", message)));
    renderPage(<MembersPage />);
    const sheet = await invite();
    expect(within(sheet).queryByText(/não aparece porque/)).not.toBeInTheDocument();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Criar a própria conta/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    expect(await within(sheet).findByText(message)).toBeInTheDocument();
  });

  it.each([
    ["Esta pessoa já é membro da conta.", ""],
    ["Já existe um convite pendente para este e-mail.", " Use “Reenviar” na lista de convites."],
  ])(
    "shows on the e-mail field: %s",
    async (message, hint) => {
      server.use(http.post("*/api/invitations", () => fail(422, "email", message)));
      renderPage(<MembersPage />);
      const sheet = await invite();
      await userEvent.type(within(sheet).getByLabelText("E-mail"), "bia@exemplo.com");
      await userEvent.click(within(sheet).getByRole("radio", { name: /^Corretor/ }));
      await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
      expect(await within(sheet).findByText(message + hint)).toBeInTheDocument();
      expect(within(sheet).getByLabelText("E-mail")).toHaveFocus();
    },
  );

  it("keeps the form after a 429", async () => {
    server.use(http.post("*/api/invitations", () => fail(429, null, "Limite de hoje.", "daily_limit_reached", 60)));
    renderPage(<MembersPage />);
    const sheet = await invite();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "bia@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Corretor/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    expect(await within(sheet).findByRole("alert")).toHaveTextContent("Limite de hoje.");
    expect(within(sheet).getByLabelText("E-mail")).toHaveValue("bia@exemplo.com");
  });
});

describe("an invitation without a clear answer", () => {
  const doubt = "Não deu para confirmar se o convite foi enviado.";
  it.each([
    ["500", () => fail(500), `${doubt} Toque de novo em Enviar convite: se ele já existir, a tela avisa.`],
    ["no answer", () => HttpResponse.error(), `${doubt} Verifique sua conexão e toque de novo em Enviar convite: se ele já existir, a tela avisa.`],
    ["the e-mail did not go", () => fail(502, null, "x", "external_service_error"), "Não foi possível concluir. O problema é nosso, não da sua conexão. Tente de novo em alguns minutos."],
    ["refused", () => fail(403), "Você não tem permissão para fazer isso."],
  ])("%s: says it in the sheet, and the list is read again", async (_, answer, said) => {
    server.use(
      http.post("*/api/invitations", () => {
        invitations = [pending];
        return answer();
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await invite();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    expect((await within(sheet).findByRole("alert")).textContent).toBe(said);
    expect(within(sheet).getByLabelText("E-mail")).toHaveValue("davi@exemplo.com");
    expect(await screen.findByText("Convites pendentes")).toBeInTheDocument();
  });
});

describe("closing a sheet", () => {
  const typed: [string, () => Promise<HTMLElement>][] = [
    [
      "a typed e-mail",
      async () => {
        const sheet = await invite();
        await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
        return sheet;
      },
    ],
    [
      "a changed role",
      async () => {
        const sheet = await manage("Bia Exemplo");
        await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
        return sheet;
      },
    ],
  ];

  it.each(typed)("asks before discarding %s", async (_, change) => {
    renderPage(<MembersPage />);
    const sheet = await change();
    await userEvent.keyboard("{Escape}");
    const question = await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    await userEvent.click(within(question).getByRole("button", { name: "Continuar editando" }));
    expect(sheet).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
  });

  it.each([
    ["Convidar pessoa", invite],
    ["Gerenciar", () => manage("Bia Exemplo")],
  ])("closes %s at once when nothing changed", async (_, open) => {
    renderPage(<MembersPage />);
    const sheet = await open();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("forgets the question when the invitation is sent behind it", async () => {
    let answer = () => {};
    const sent = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      http.post("*/api/invitations", async () => {
        await sent;
        return HttpResponse.json({ data: pending }, { status: 201 });
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await invite();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar convite" }));
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("alertdialog");
    answer();
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    await invite();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it.each([
    ["an invitation", "Convite enviado para davi@exemplo.com.", "Enviar convite", async () => {
      const sheet = await invite();
      await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
      return sheet;
    }],
    ["a changed role", "Papel alterado.", "Salvar", () => manage("Bia Exemplo")],
  ])("keeps the sheet opened after %s that was left behind", async (_, notice, send, open) => {
    let answer = () => {};
    const sent = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const late = async ({ request }: { request: Request }) => {
      await sent;
      return HttpResponse.json({ data: pending }, { status: successOf(request) });
    };
    server.use(http.post("*/api/invitations", late), http.patch("*/api/members/:id", late));
    const success = vi.spyOn(toast, "success");
    renderPage(<MembersPage />);
    const first = await open();
    await userEvent.click(within(first).getByRole("radio", { name: /^Assistente/ }));
    await userEvent.click(within(first).getByRole("button", { name: send }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(first).not.toBeInTheDocument());
    const second = await open();
    await userEvent.click(within(second).getByRole("radio", { name: /^Administrador/ }));
    answer();
    await waitFor(() => expect(success).toHaveBeenCalledWith(notice));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(second).toBeInTheDocument();
    expect(within(second).getByRole("radio", { name: /^Administrador/ })).toBeChecked();
  });
});

describe("a request that fails after its sheet was discarded", () => {
  it.each<[string, (() => Response) | undefined, string | false]>([
    ["the e-mail did not go", () => fail(502, null, "x", "external_service_error"), false],
    ["the invitation may have gone", undefined, "O envio de “Convidar pessoa” pode ter sido salvo. Confira nos convites pendentes antes de repetir."],
  ])("says that %s", async (_, answer, unconfirmed) => {
    const { held, release, fail: failed } = heldRequest();
    server.use(http.post("*/api/invitations", answer ? async () => { await held; return answer(); } : failed));
    renderPage(<MembersPage />);
    const sheet = await invite();
    await userEvent.type(within(sheet).getByLabelText("E-mail"), "davi@exemplo.com");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    await expectFailureAfterDiscarding(sheet, { send: "Enviar convite", title: "Convidar pessoa", release, unconfirmed });
  });

  it("says that the role may have been changed", async () => {
    const { release, fail } = heldRequest();
    server.use(http.patch("*/api/members/:id", fail));
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    await expectFailureAfterDiscarding(sheet, { title: "Gerenciar pessoa", release });
  });
});

describe("pending invitations", () => {
  it("resends, and says when the old link died without a new e-mail", async () => {
    invitations = [pending];
    let status = 200;
    let code = "error";
    server.use(
      http.post("*/api/invitations/i-davi/resend", () =>
        status === 200 ? HttpResponse.json({ data: pending }) : fail(status, null, "x", code),
      ),
    );
    renderPage(<MembersPage />);
    const resend = within(await invited()).getByRole("button", { name: "Reenviar convite para davi@exemplo.com" });
    await userEvent.click(resend);
    expect(await screen.findByText("Convite reenviado. O link anterior não vale mais.")).toBeInTheDocument();
    code = "external_service_error";
    status = 502;
    await userEvent.click(resend);
    expect(await screen.findByText(/^O e-mail não foi enviado e o link anterior não vale mais\./)).toBeInTheDocument();
    // A 502 of the way there says nothing about the e-mail.
    code = "error";
    const failing = vi.spyOn(toast, "error");
    await userEvent.click(resend);
    const doubt =
      "Não deu para confirmar se o convite para davi@exemplo.com foi reenviado. Confira em Convites pendentes se a validade mudou e, antes de repetir, pergunte se o e-mail chegou.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(failing).toHaveBeenCalledExactlyOnceWith(doubt, expect.objectContaining({ duration: Infinity }));
    status = 200;
    await userEvent.click(resend);
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("says that a cancelling without an answer may have been done, and keeps the focus when the row leaves", async () => {
    invitations = [pending];
    server.use(
      http.delete("*/api/invitations/i-davi", () => {
        invitations = [];
        return HttpResponse.error();
      }),
    );
    const failing = vi.spyOn(toast, "error");
    renderPage(<MembersPage />);
    await userEvent.click(within(await invited()).getByRole("button", { name: "Cancelar convite para davi@exemplo.com" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar convite" }));
    const doubt =
      "Não deu para confirmar se o convite para davi@exemplo.com foi cancelado. Verifique sua conexão e confira em Convites pendentes: se ele ainda estiver lá, cancele de novo. Se saiu, veja em Pessoas na conta se a pessoa entrou.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(failing).toHaveBeenCalledExactlyOnceWith(doubt, expect.objectContaining({ duration: Infinity }));
    await waitFor(() => expect(screen.queryByText("Convites pendentes")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Pessoas na conta" })).toHaveFocus());
  });

  it("says which invitation each doubt is about, until the access changes", async () => {
    invitations = [pending, financeInvitation];
    server.use(http.delete("*/api/invitations/:id", () => fail(500, null, "x", "internal")));
    renderPage(<MembersPage />);
    for (const email of ["davi@exemplo.com", "eva@exemplo.com"]) {
      await userEvent.click(within(await invited()).getByRole("button", { name: `Cancelar convite para ${email}` }));
      await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar convite" }));
      expect(await screen.findByText(new RegExp(`se o convite para ${email} foi cancelado`))).toBeInTheDocument();
    }
    expect(screen.getAllByText(/^Não deu para confirmar se o convite para/)).toHaveLength(2);
    act(() => dropNoticesWithData());
    await waitFor(() => expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument());
  });

  it.each([
    ["resending", "Reenviar convite para davi@exemplo.com", /^Não deu para confirmar se o convite para davi@exemplo\.com foi reenviado\./],
    ["cancelling", "Cancelar convite para davi@exemplo.com", /^Não deu para confirmar se o convite para davi@exemplo\.com foi cancelado\./],
  ])("says that nobody knows about the %s also to whoever already left the page", async (action, name, doubt) => {
    invitations = [pending];
    const { release, fail: failed } = heldRequest();
    server.use(http.post("*/api/invitations/i-davi/resend", failed), http.delete("*/api/invitations/i-davi", failed));
    renderPage(
      <PageLeftBehind>
        <MembersPage />
      </PageLeftBehind>,
    );
    await userEvent.click(within(await invited()).getByRole("button", { name }));
    if (action === "cancelling") {
      await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar convite" }));
    }
    await hidePage(true);
    release();
    expect(await screen.findByText(doubt)).toBeInTheDocument();
  });

  it("does not speak of who joined after a cancelling without an answer of an invitation to create an own account", async () => {
    invitations = [{ ...pending, kind: "own_account", role: undefined }];
    server.use(http.delete("*/api/invitations/i-davi", () => fail(500)));
    renderPage(<MembersPage />);
    await userEvent.click(within(await invited()).getByRole("button", { name: "Cancelar convite para davi@exemplo.com" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar convite" }));
    expect(await screen.findByText(/se ele ainda estiver lá, cancele de novo\.$/)).toBeInTheDocument();
  });

  it("cancels after confirming and moves focus to the members heading when the list is gone", async () => {
    invitations = [pending];
    server.use(
      http.delete("*/api/invitations/i-davi", () => {
        invitations = [];
        return HttpResponse.json({ data: pending });
      }),
    );
    renderPage(<MembersPage />);
    await userEvent.click(within(await invited()).getByRole("button", { name: "Cancelar convite para davi@exemplo.com" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o convite?" });
    expect(dialog).toHaveTextContent("O link enviado para davi@exemplo.com deixará de funcionar.");
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar convite" }));
    await waitFor(() => expect(screen.queryByText("Convites pendentes")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Pessoas na conta" })).toHaveFocus());
  });
});

describe("manage", () => {
  const update = (respond: (body: unknown) => Response) =>
    http.patch("*/api/members/:id", async ({ request }) => respond(await request.json()));

  it("lets the owner grant finance access only to an administrator or a broker", async () => {
    let sent: unknown;
    server.use(update((body) => {
      sent = body;
      return HttpResponse.json({ data: bia });
    }));
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    expect(within(sheet).getByRole("radio", { name: /^Corretor/ })).toBeChecked();
    expect(within(sheet).getByRole("checkbox", { name: "Pode ver o financeiro" })).not.toBeChecked();
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Assistente/ }));
    expect(within(sheet).queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Administrador/ }));
    await userEvent.click(within(sheet).getByRole("checkbox", { name: "Pode ver o financeiro" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Papel alterado.")).toBeInTheDocument();
    expect(sent).toEqual({ role: "admin", finance_granted: true, shown: { role: "broker", finance_granted: false } });
    await waitFor(() =>
      expect(within(screen.getByRole("table")).getByRole("button", { name: "Gerenciar Bia Exemplo" })).toHaveFocus(),
    );
  });

  it("gives an administrator no finance option, except the role a member already has", async () => {
    let sent: unknown;
    server.use(as("admin"), update((body) => {
      sent = body;
      return HttpResponse.json({ data: bia });
    }));
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    expect(radios(sheet)).toEqual(["assistant", "broker", "admin"]);
    expect(within(sheet).queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Administrador/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toEqual({ role: "admin", shown: { role: "broker", finance_granted: false } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(await manage("Caio Exemplo")).getByRole("radio", { name: /^Financeiro/ })).toBeChecked();
  });

  it("removes after confirming and moves focus to the list heading", async () => {
    server.use(
      http.delete("*/api/members/m-bia", () => {
        members = [ana, caio];
        return HttpResponse.json({ data: bia });
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    await userEvent.click(within(sheet).getByRole("button", { name: "Remover da conta" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover Bia Exemplo?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover membro" }));
    expect(await screen.findByText("Bia Exemplo não faz mais parte da conta.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Gerenciar Bia Exemplo" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Pessoas na conta" })).toHaveFocus());
  });

  it.each([
    [404, "Esta pessoa já não faz parte da conta."],
    [403, "Você não tem permissão para fazer isso."],
  ])("closes and reloads the list on a %i", async (status, message) => {
    server.use(update(() => {
      members = [ana, caio];
      return fail(status);
    }));
    renderPage(<MembersPage />);
    await userEvent.click(within(await manage("Bia Exemplo")).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.queryByText("Bia Exemplo")).not.toBeInTheDocument());
  });

  it("keeps the role of the last person who can answer a request to erase", async () => {
    const reason = "Só esta pessoa pode responder a um pedido de apagamento. Convide outro administrador antes.";
    server.use(
      update(() => HttpResponse.json({ error: { code: "refused", field: null, message: reason } }, { status: 409 })),
    );
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    const [saved] = within(sheet).getAllByRole("radio", { checked: true });
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Administrador/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByRole("alert")).toHaveTextContent(reason);
    await waitFor(() => expect(saved).toBeChecked());
  });

  it.each<[string, Partial<Member>, Partial<Member>, RegExp]>([
    ["the role", {}, { role: "assistant" }, /^Pode ver o financeiro/],
    ["the finance access", { finance_granted: true }, { finance_granted: false }, /^Administrador/],
  ])("does not undo %s changed on another device while the sheet was open", async (_, before, after, chosen) => {
    members = [ana, { ...bia, ...before }, caio];
    server.use(
      http.patch("*/api/members/m-bia", async ({ request }) => {
        const { shown, ...change } = (await request.json()) as Partial<Member> & { shown?: Partial<Member> };
        const saved = members[1];
        const isStale = shown && (shown.role !== saved.role || shown.finance_granted !== saved.finance_granted);
        if (isStale) return fail(409);
        members = [ana, { ...saved, ...change }, caio];
        return HttpResponse.json({ data: members[1] });
      }),
    );
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    const elsewhere = { ...bia, ...before, ...after };
    members = [ana, elsewhere, caio];
    await userEvent.click(within(sheet).getByLabelText(chosen));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByRole("alert")).toHaveTextContent("Estes dados foram alterados em outro lugar.");
    expect(members[1]).toEqual(elsewhere);
    expect(screen.queryByText("Papel alterado.")).not.toBeInTheDocument();

    await userEvent.click(within(sheet).getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    await waitFor(async () => expect(within(await people()).getByText("Bia Exemplo").closest("tr")).toHaveTextContent(after.role ? "Assistente" : "Corretor"));
    const again = await manage("Bia Exemplo");
    expect(within(again).getByRole("radio", { checked: true })).toHaveAttribute("value", elsewhere.role);
    await userEvent.click(within(again).getByRole("radio", { name: /^Administrador/ }));
    expect(within(again).getByRole("checkbox")).not.toBeChecked();
    await userEvent.click(within(again).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Papel alterado.")).toBeInTheDocument();
    expect(members[1]).toMatchObject({ role: "admin", finance_granted: false });
  });

  it("offers to reload on a 409", async () => {
    server.use(update(() => fail(409)));
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByRole("alert")).toHaveTextContent("Estes dados foram alterados em outro lugar.");
    members = [ana, { ...bia, role: "admin" }];
    await userEvent.click(within(sheet).getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await within(await people()).findByText("Administrador")).toBeInTheDocument();
  });
});

describe("in an agency", () => {
  beforeEach(() =>
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({
          data: {
            id: "ana",
            name: "Ana Exemplo",
            workspace: { id: "conta", role: "owner", permissions: manager },
            workspaces: [
              { id: "outra", name: "Ana Exemplo", kind: "individual", role: "owner" },
              { id: "conta", name: "Imobiliária Exemplo", kind: "agency", role: "owner" },
            ],
          },
        }),
      ),
    ),
  );

  it("invites and manages only brokers and admins", async () => {
    renderPage(<MembersPage />);
    expect(radios(await invite())).toEqual(["broker", "admin"]);
    await userEvent.keyboard("{Escape}");
    const sheet = await manage("Bia Exemplo");
    expect(radios(sheet)).toEqual(["broker", "admin"]);
    expect(within(sheet).getByRole("checkbox", { name: "Pode ver o financeiro" })).toBeInTheDocument();
  });

  it("asks before losing the new role, and waits while it is saved, on the way to the removal", async () => {
    const user = { id: "ana", name: "Ana Exemplo", email: "ana@exemplo.com", phone: "+5511912345678", departures_enabled: true };
    const workspace = { id: "conta", role: "owner", permissions: manager };
    const workspaces = [{ id: "conta", name: "Imobiliária Exemplo", kind: "agency", role: "owner" }];
    const { held, release, fail: answer } = heldRequest();
    let reads = 0;
    server.use(
      http.get("*/api/me", () => {
        reads += 1;
        return HttpResponse.json({ data: { ...user, workspace, workspaces } });
      }),
      http.patch("*/api/members/:id", answer),
    );
    // There is no router here to follow the link.
    const stay = (event: MouseEvent) => event.target instanceof Element && event.target.closest("a") && event.preventDefault();
    window.addEventListener("click", stay, true);
    onTestFinished(() => window.removeEventListener("click", stay, true));
    renderPage(<MembersPage />);
    let sheet = await manage("Bia Exemplo");
    expect(reads).toBe(1);
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Administrador/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    const link = within(sheet).getByRole("link", { name: "Remover da imobiliária" });
    await userEvent.click(link);
    expect(link).toHaveAttribute("aria-disabled", "true");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    release();
    await held;
    await waitFor(() => expect(link).toHaveAttribute("aria-disabled", "false"));
    await userEvent.click(link);
    await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
    expect(within(sheet).getByRole("radio", { name: /^Administrador/ })).toBeChecked();
    await userEvent.click(link);
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    sheet = await manage("Bia Exemplo");
    await userEvent.click(within(sheet).getByRole("link", { name: "Remover da imobiliária" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
  });

  it("leads to the page that removes somebody, when departures are on", async () => {
    const user = { id: "ana", name: "Ana Exemplo", email: "ana@exemplo.com", phone: "+5511912345678", departures_enabled: true };
    const workspace = { id: "conta", role: "owner", permissions: manager };
    const workspaces = [{ id: "conta", name: "Imobiliária Exemplo", kind: "agency", role: "owner" }];
    server.use(http.get("*/api/me", () => HttpResponse.json({ data: { ...user, workspace, workspaces } })));
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    expect(within(sheet).getByRole("link", { name: "Remover da imobiliária" })).toHaveAttribute(
      "href",
      "/configuracoes/membros/m-bia/remover",
    );
    expect(within(sheet).queryByText(/Ainda não é possível/)).not.toBeInTheDocument();
  });

  it("says that nobody can be removed yet", async () => {
    renderPage(<MembersPage />);
    const sheet = await manage("Bia Exemplo");
    expect(within(sheet).getByText("Ainda não é possível remover pessoas de uma imobiliária.")).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: "Remover da conta" })).not.toBeInTheDocument();
  });

  it("speaks of the team", async () => {
    members = [ana];
    renderPage(<MembersPage />);
    expect(await screen.findByText("Convide os corretores da sua equipe.")).toBeInTheDocument();
    expect(screen.getByText("Sua equipe e o que cada pessoa pode fazer.")).toBeInTheDocument();
  });
});

describe("the page left behind", () => {
  const lost = "O que você digitou não foi salvo.";
  const leaveChoosing = async () => {
    const client = createQueryClient();
    renderPage(<><PeopleWatch /><PageLeftBehind><MembersPage /></PageLeftBehind></>, "", client);
    await userEvent.click(within(await manage("Bia Exemplo")).getByRole("radio", { name: /^Assistente/ }));
    await hidePage(true);
    return client;
  };

  it("comes back with the sheet and the role that was chosen", async () => {
    await leaveChoosing();
    await hidePage(false);
    const sheet = await screen.findByRole("dialog", { name: "Bia Exemplo" });
    expect(within(sheet).getByRole("radio", { name: /^Assistente/ })).toBeChecked();
    await act(() => new Promise((resolve) => setTimeout(resolve, 200)));
    expect(screen.queryByText(lost)).not.toBeInTheDocument();
  });

  it("says that it is gone when the person left the team meanwhile", async () => {
    await leaveChoosing();
    members = [ana, caio];
    await hidePage(false);
    expect(await screen.findByText(lost)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("keeps the members for 1 hour and the invitations for the time of before, and drops both with the role", async () => {
    invitations = [pending];
    const client = await leaveChoosing();
    const read = (list: string) => client.getQueryCache().find({ queryKey: ["workspace-people", list, 1] });
    expect(read("members")?.gcTime).toBe(60 * 60_000);
    expect(read("invitations")?.gcTime).toBe(5 * 60_000);
    server.use(as("admin"));
    await act(() => client.refetchQueries({ queryKey: ["current-user"] }));
    await waitFor(() => expect(read("members")).toBeUndefined());
    expect(read("invitations")).toBeUndefined();
  });
});

it.each([
  ["when a member is removed", () => HttpResponse.json({ data: bia }), true],
  ["when somebody else had removed the member", () => fail(404, null, "Não encontrado", "not_found"), true],
  ["when the answer is lost and the member left the list", () => {
    members = [ana, caio];
    return HttpResponse.error();
  }, true],
  ["and not when the member is still in the list, on another page of it", () => {
    server.use(
      http.get("*/api/members", ({ request }) => {
        const number = Number(new URL(request.url).searchParams.get("page"));
        return HttpResponse.json({ data: number === 1 ? [ana, caio] : [bia], meta: { page: number, per_page: 100, total: 101 } });
      }),
    );
    return HttpResponse.error();
  }, false],
  ["and not when nothing answers", () => {
    server.use(http.get("*/api/members", () => HttpResponse.error()));
    return HttpResponse.error();
  }, false],
  ["and not when it is refused", () => fail(409, null, "Não dá", "refused"), false],
] as const)("tells every tab %s", async (_when, answer, isTold) => {
  const channel = new BroadcastChannel("customer-erasure");
  onTestFinished(() => channel.close());
  const told = vi.fn();
  channel.onmessage = ({ data }) => told(data);
  const client = createQueryClient();
  server.use(http.delete("*/api/members/m-bia", answer));
  renderPage(<MembersPage />, "", client);
  await userEvent.click(within(await manage("Bia Exemplo")).getByRole("button", { name: "Remover da conta" }));
  await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover membro" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  if (isTold) await waitFor(() => expect(told).toHaveBeenCalledWith({ id: "", reason: "departed" }));
  // A reading without an answer is tried again for some seconds: the last word is only then, and not in the next test.
  await waitFor(() => expect(client.isFetching()).toBe(0), { timeout: 15_000 });
  await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
  expect(told).toHaveBeenCalledTimes(isTold ? 1 : 0);
}, 20_000);

it("without network, tells every tab only when it is back and the member left the list", async () => {
  const channel = new BroadcastChannel("customer-erasure");
  onTestFinished(() => {
    channel.close();
    onlineManager.setOnline(true);
  });
  const told = vi.fn();
  channel.onmessage = ({ data }) => told(data);
  server.use(
    http.delete("*/api/members/m-bia", () => {
      members = [ana, caio];
      onlineManager.setOnline(false);
      return HttpResponse.error();
    }),
  );
  renderPage(<MembersPage />);
  await userEvent.click(within(await manage("Bia Exemplo")).getByRole("button", { name: "Remover da conta" }));
  await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover membro" }));
  await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
  expect(told).not.toHaveBeenCalled();
  act(() => onlineManager.setOnline(true));
  await waitFor(() => expect(told).toHaveBeenCalledTimes(1));
});

it("does not bring the names back when a reading fails after the refusal", async () => {
  invitations = [pending];
  const client = createQueryClient();
  renderPage(<><PeopleWatch /><MembersPage /></>, "", client);
  await people();
  await invited();
  const answer = async (response: () => ReturnType<typeof fail>) => {
    server.use(http.get("*/api/members", response), http.get("*/api/invitations", response));
    // The error of a reading tried again comes after the waits of the retries.
    await act(() => client.refetchQueries({ queryKey: ["workspace-people"] }));
  };
  await answer(() => fail(403, null, "Sem permissão", "forbidden"));
  expect(await screen.findAllByText("Acesso não permitido")).toHaveLength(2);
  await answer(() => fail(500, null, "Erro", "internal"));
  await waitFor(() => expect(screen.queryByText("Acesso não permitido")).not.toBeInTheDocument(), { timeout: 15_000 });
  expect(screen.getAllByRole("button", { name: "Tentar novamente" })).toHaveLength(2);
  for (const name of ["Bia Exemplo", "Caio Exemplo", pending.email]) expect(screen.queryByText(name)).not.toBeInTheDocument();
}, 20_000);
