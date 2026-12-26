import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import type { AgencyRule } from "../api/use-agency-rule";
import { AgencyRuleSection } from "./agency-rule-section";
import { MembersPage } from "./members-page";
import { PeopleWatch } from "./people-watch";
import type { Role } from "./roles";
import { fail, renderPage, signedIn } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const url = "*/api/agency-rule";
const terms = (hold_days: number, text_version = 1) => ({ hold_days, text_version });
const accepted = (hold_days: number, text_version = 1) => ({
  ...terms(hold_days, text_version),
  accepted_at: "2026-12-01T15:00:00Z",
});
let rule: AgencyRule;
let sent: unknown[];
const save = (method: "put" | "post", respond: () => Response) =>
  http[method](method === "put" ? url : `${url}/acceptances`, async ({ request }) => {
    sent.push(await request.json());
    return respond();
  });
const ok = () => HttpResponse.json({ data: rule });

beforeEach(() => {
  sent = [];
  rule = { current: terms(30), accepted: accepted(90) };
  server.use(http.get(url, ok));
});
afterEach(() => {
  toast.dismiss();
});

const section = () => screen.findByRole("region", { name: "Regra da imobiliária" });
const click = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
// Up to date, the section is one closed line.
const openRule = async () => userEvent.click(await screen.findByRole("button", { name: /^Regra da imobiliária Prazo de/ }));
const box = () => screen.getByRole("checkbox", { name: /^Li e aceito esta regra\./ });

describe("who sees what", () => {
  it.each<[string, AgencyRule, string]>([
    ["the same", { current: terms(90), accepted: accepted(90) }, "Você aceitou em 01/12/2026 12:00, com prazo de 90 dias"],
    ["a new deadline", { current: terms(1), accepted: accepted(90) }, "Você aceitou 90 dias. O prazo atual é de 1 dia."],
    ["a new text", { current: terms(90, 2), accepted: accepted(90) }, "O texto da regra mudou. O prazo continua de 90 dias."],
    ["both new", { current: terms(30, 2), accepted: accepted(90) }, "O texto da regra mudou. Você aceitou 90 dias, e o prazo atual é de 30 dias."],
    ["nothing accepted", { current: terms(90) }, "Você ainda não aceitou a regra desta imobiliária."],
  ])("tells a broker about %s", async (_name, given, text) => {
    rule = given;
    renderPage(<AgencyRuleSection role="broker" hasTeam />);
    await waitFor(async () => expect(await section()).toHaveTextContent(text));
    expect(screen.queryByRole("button", { name: /prazo$/ })).not.toBeInTheDocument();
    const isNew = text.includes("atual") || text.includes("mudou") || text.includes("ainda não");
    expect(screen.queryAllByRole("button", { name: "Ler e aceitar" })).toHaveLength(isNew ? 1 : 0);
  });

  it.each<[string, Role, AgencyRule, boolean]>([
    ["the owner with a deadline", "owner", { current: terms(90) }, false],
    ["the owner without a deadline", "owner", {}, true],
    ["a broker up to date", "broker", { current: terms(90), accepted: accepted(90) }, false],
    ["an admin up to date", "admin", { current: terms(90), accepted: accepted(90) }, false],
    ["an admin without a deadline", "admin", { accepted: accepted(90) }, true],
    ["a broker with a new deadline", "broker", { current: terms(30), accepted: accepted(90) }, true],
    ["a broker with a new text", "broker", { current: terms(90, 2), accepted: accepted(90) }, true],
    ["a broker who accepted nothing", "broker", { current: terms(90) }, true],
  ])("closes only what asks for nothing: %s", async (_name, role, given, staysOpen) => {
    rule = given;
    renderPage(<AgencyRuleSection role={role} hasTeam />);
    if (staysOpen) {
      await waitFor(async () => expect(within(await section()).getAllByText(/prazo|regra desta/)[0]).toBeVisible());
      expect(screen.queryByRole("button", { expanded: true })).not.toBeInTheDocument();
      return;
    }
    const line = await screen.findByRole("button", { name: "Regra da imobiliária Prazo de 90\u00a0dias", expanded: false });
    expect(screen.queryByRole("button", { name: "Ler a regra" })).not.toBeInTheDocument();
    await userEvent.click(line);
    expect(screen.getByRole("button", { name: "Regra da imobiliária", expanded: true })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Ler a regra" })).toBeVisible();
  });

  it("asks only the owner to set a missing deadline, without suggesting one", async () => {
    rule = {};
    const { unmount } = renderPage(<AgencyRuleSection role="admin" hasTeam />);
    expect(await screen.findByText(/^O titular ainda não definiu o prazo/)).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    unmount();
    renderPage(<AgencyRuleSection role="owner" hasTeam={false} />);
    await click("Definir prazo");
    const field = screen.getByLabelText("Prazo dos negócios retidos, em dias");
    expect(field).toHaveValue("");
    server.use(
      save("put", () => {
        rule = { current: terms(60) };
        return ok();
      }),
    );
    await userEvent.type(field, "60");
    await click("Salvar");
    // Now up to date, and still open: the focus comes back to the button that was used.
    await waitFor(() => expect(screen.getByRole("button", { name: "Alterar prazo" })).toHaveFocus());
  });

  it("shows nothing to a broker while there is neither a deadline nor an acceptance", async () => {
    rule = {};
    renderPage(<AgencyRuleSection role="broker" hasTeam />);
    await waitFor(() => expect(screen.queryByRole("region", { name: "Regra da imobiliária" })).not.toBeInTheDocument());
  });

  it("recovers from a failed read", async () => {
    server.use(http.get(url, () => fail(422), { once: true }));
    renderPage(<AgencyRuleSection role="broker" hasTeam />);
    expect(await screen.findByText("Não foi possível carregar a regra.")).toBeInTheDocument();
    await click("Tentar novamente");
    expect(await screen.findByRole("button", { name: "Ler e aceitar" })).toBeInTheDocument();
  });

  it.each([["individual", 0], ["agency", 1]] as const)("asks for the rule in an %s account %i times", async (kind, times) => {
    const asked = vi.fn(ok);
    const workspace = { id: "conta", role: "owner", permissions: [] };
    server.use(
      http.get(url, asked),
      signedIn(workspace, [{ id: "conta", name: "Conta Exemplo", kind, role: "owner", is_suspended: false }]),
      http.get("*/api/members", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    );
    renderPage(<MembersPage />);
    await screen.findByRole("table", { name: /^Pessoas na conta/ });
    expect(asked).toHaveBeenCalledTimes(times);
  });
});

describe("the owner", () => {
  beforeEach(() => {
    rule = { current: terms(90) };
  });

  it("changes the deadline and is told to warn the team", async () => {
    server.use(
      save("put", () => {
        rule = { current: terms(30) };
        return ok();
      }),
    );
    renderPage(<AgencyRuleSection role="owner" hasTeam />);
    await openRule();
    await click("Alterar prazo");
    const field = screen.getByLabelText("Prazo dos negócios retidos, em dias");
    expect(field).toHaveValue("90");
    for (const wrong of ["0", "181", "1,5", ""]) {
      await userEvent.clear(field);
      if (wrong) await userEvent.type(field, wrong);
      await click("Salvar");
      expect(await screen.findByText("Informe um número inteiro de 1 a 180.")).toBeInTheDocument();
    }
    expect(sent).toEqual([]);
    await userEvent.type(field, "30");
    await click("Salvar");
    expect(await screen.findByText("Prazo alterado para 30 dias.")).toBeInTheDocument();
    expect(screen.getByText("Avise a equipe: cada pessoa vê o novo prazo em Membros.")).toBeInTheDocument();
    expect(sent).toEqual([{ hold_days: 30 }]);
    expect(await section()).toHaveTextContent("Prazo dos negócios retidos: 30 dias");
    await waitFor(() => expect(screen.getByRole("button", { name: "Alterar prazo" })).toHaveFocus());
  });

  it("reads the rule again when someone changed it meanwhile", async () => {
    server.use(
      save("put", () => {
        rule = { current: terms(60) };
        return fail(409, null, "Erro", "conflict");
      }),
    );
    renderPage(<AgencyRuleSection role="owner" hasTeam />);
    await openRule();
    await click("Alterar prazo");
    await userEvent.type(screen.getByLabelText("Prazo dos negócios retidos, em dias"), "{Backspace}");
    await click("Salvar");
    await click("Recarregar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await section()).toHaveTextContent("Prazo dos negócios retidos: 60 dias");
  });

  it("reads the rule and comes back to the button", async () => {
    renderPage(<AgencyRuleSection role="owner" hasTeam />);
    await openRule();
    await click("Ler a regra");
    const sheet = await screen.findByRole("dialog", { name: "Regra da imobiliária" });
    expect(within(sheet).getByRole("heading", { level: 3, name: "Negócios retidos: até 90\u00a0dias" })).toBeInTheDocument();
    expect(within(sheet).queryByRole("checkbox")).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Ler a regra" })).toHaveFocus());
  });
});

describe("accepting a new rule", () => {
  const open = async () => {
    renderPage(<AgencyRuleSection role="broker" hasTeam />);
    await click("Ler e aceitar");
    return screen.findByRole("dialog", { name: "Regra da imobiliária" });
  };

  it("shows both numbers, needs the box, and leaves the focus on the section", async () => {
    server.use(
      save("post", () => {
        rule = { current: terms(30), accepted: accepted(30) };
        return ok();
      }),
    );
    const sheet = await open();
    expect(sheet).toHaveTextContent("Você aceitou90 dias, em 01/12/2026 12:00");
    expect(sheet).toHaveTextContent("Regra atual30 dias");
    await click("Aceitar regra");
    expect(box()).toHaveFocus();
    expect(box()).toHaveAccessibleDescription("Marque a caixa para aceitar a regra.");
    expect(sent).toEqual([]);
    await userEvent.click(box());
    await click("Aceitar regra");
    expect(await screen.findByText("Você aceitou a nova regra, com prazo de 30 dias.")).toBeInTheDocument();
    expect(sent).toEqual([{ accepted: true, text_version: 1, hold_days: 30 }]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Regra da imobiliária" })).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Ler e aceitar" })).not.toBeInTheDocument();
  });

  it.each([
    ["hold_days", 422, "validation_error"],
    [null, 409, "conflict"],
  ] as const)("shows the rule again, unticked, when it changed (%s, %i)", async (field, status, code) => {
    server.use(
      save("post", () => {
        rule = { current: terms(15), accepted: accepted(90) };
        return fail(status, field, "Erro", code);
      }),
    );
    const sheet = await open();
    await userEvent.click(box());
    await click("Aceitar regra");
    expect(await within(sheet).findByText("Regra atual")).toBeInTheDocument();
    await waitFor(() => expect(sheet).toHaveTextContent("Regra atual15 dias"));
    expect(within(sheet).getByRole("alert")).toHaveTextContent("A regra mudou. Leia de novo antes de aceitar.");
    await waitFor(() => expect(box()).not.toBeChecked());
  });

  it("drops the tick when the deadline changed before the answer, on the way back to the page", async () => {
    const sheet = await open();
    await userEvent.click(box());
    rule = { current: terms(60), accepted: accepted(90) };
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    await waitFor(() => expect(sheet).toHaveTextContent("Regra atual60 dias"));
    expect(box()).not.toBeChecked();
    expect(within(sheet).getByRole("alert")).toHaveTextContent("A regra mudou. Leia de novo antes de aceitar.");
    await click("Aceitar regra");
    expect(sent).toEqual([]);
    server.use(save("post", ok));
    await userEvent.click(box());
    expect(within(sheet).queryByRole("alert")).not.toBeInTheDocument();
    await click("Aceitar regra");
    await waitFor(() => expect(sent).toEqual([{ accepted: true, text_version: 1, hold_days: 60 }]));
  });

  it("takes a conflict as accepted when the other answer accepted this same rule", async () => {
    server.use(
      save("post", () => {
        rule = { current: terms(30), accepted: accepted(30) };
        return fail(409, null, "Erro", "conflict");
      }),
    );
    await open();
    await userEvent.click(box());
    await click("Aceitar regra");
    expect(await screen.findByText("Você aceitou a nova regra, com prazo de 30 dias.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("answers once, and says nothing yet, while a conflict is being checked", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      save("post", () => {
        rule = { current: terms(30), accepted: accepted(30) };
        server.use(http.get(url, () => held.then(ok)));
        return fail(409, null, "Erro", "conflict");
      }),
    );
    const sheet = await open();
    await userEvent.click(box());
    await click("Aceitar regra");
    await waitFor(() => expect(sent).toHaveLength(1));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(within(sheet).queryByRole("alert")).not.toBeInTheDocument();
    await click("Aceitando…");
    release();
    expect(await screen.findByText("Você aceitou a nova regra, com prazo de 30 dias.")).toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("keeps the box ticked when only the connection failed", async () => {
    server.use(save("post", () => HttpResponse.error()));
    await open();
    await userEvent.click(box());
    await click("Aceitar regra");
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se foi salvo.");
    expect(box()).toBeChecked();
  });

  it("asks to reload for a text this page does not have, with nothing to accept", async () => {
    rule = { current: terms(90, 2), accepted: accepted(90) };
    const sheet = await open();
    expect(within(sheet).getByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(within(sheet).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: "Aceitar regra" })).not.toBeInTheDocument();
  });
});

describe("the deadline on a page left behind", () => {
  const as = (role: Role) =>
    signedIn({ id: "conta", role, permissions: ["member:read", "member:write"] }, [
      { id: "conta", kind: "agency", name: "Imobiliária Exemplo", role },
    ] as never);
  async function leaveTyping() {
    rule = {};
    const none = { data: [], meta: { page: 1, per_page: 20, total: 0 } };
    server.use(
      as("owner"),
      http.get("*/api/members", () => HttpResponse.json(none)),
      http.get("*/api/invitations", () => HttpResponse.json(none)),
    );
    const client = createQueryClient();
    renderPage(<><PeopleWatch /><PageLeftBehind><MembersPage /></PageLeftBehind></>, "", client);
    await click("Definir prazo");
    await userEvent.type(screen.getByLabelText("Prazo dos negócios retidos, em dias"), "60");
    await hidePage(true);
    return client;
  }

  it("comes back with what was typed after the 5 minutes of the cache", async () => {
    const client = await leaveTyping();
    // As the cache does by itself.
    act(() => client.removeQueries({ type: "inactive", predicate: ({ gcTime }) => (gcTime ?? 0) <= 5 * 60_000 }));
    await hidePage(false);
    expect(await screen.findByLabelText("Prazo dos negócios retidos, em dias")).toHaveValue("60");
    expect(screen.queryByText("O que você digitou não foi salvo.")).not.toBeInTheDocument();
  });

  it.each([
    ["everything", undefined],
    ["the rule", ["agency-rule"]],
  ])("closes, and says once that the text is gone, when %s left the memory after the hour", async (_, only) => {
    const client = await leaveTyping();
    act(() => client.removeQueries({ type: "inactive", predicate: ({ queryKey }) => !only || only.some((key) => queryKey.includes(key)) }));
    await hidePage(false);
    expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
    expect(screen.getAllByText("O que você digitou não foi salvo.")).toHaveLength(1);
    await click("Definir prazo");
    expect(await screen.findByLabelText("Prazo dos negócios retidos, em dias")).toHaveValue("");
  });

  it("leaves at once when the role changes", async () => {
    const client = await leaveTyping();
    const read = () => client.getQueryCache().getAll().filter(({ queryKey }) => queryKey.includes("agency-rule"));
    expect(read()).toHaveLength(1);
    server.use(as("admin"));
    await act(() => client.refetchQueries({ queryKey: ["current-user"] }));
    await waitFor(() => expect(read()).toHaveLength(0));
  });
});
