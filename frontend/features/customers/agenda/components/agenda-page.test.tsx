import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { Toaster } from "@/components/ui/sonner";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { AgendaPage } from "./agenda-page";
import { ana, birthday, caio, followUp, pageOf, serveFollowUps } from "./test-support";

const manager = ["customer:read", "customer:write", "customer:manage"];
let rows: components["schemas"]["FollowUpDto"][];

function open(
  searchParams = "?ver=follow-ups",
  permissions = manager,
  onUrlUpdate?: OnUrlUpdateFunction,
  kind?: "individual" | "agency",
) {
  return renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <AgendaPage />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    kind,
  );
}

const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const remove = async (action: string) => {
  await press(`Editar: ${action}`);
  await userEvent.click(await screen.findByRole("button", { name: "Remover follow-up" }));
  await press("Remover");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
};
const group = (name: string) => screen.findByRole("region", { name });
const many = (count: number, name: string, days: number) =>
  Array.from({ length: count }, (_, index) => followUp(`${name}-${index}`, days));
const actionsOf = (region: HTMLElement) =>
  within(region)
    .getAllByRole("listitem")
    .map((row) => row.querySelector("p")?.textContent);
const drop = (id: unknown) => {
  rows = rows.filter((row) => row.id !== id);
};

describe("AgendaPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    serveMembers([member(caio, "Caio Teste"), member(ana, "Ana Exemplo", true)]);
    rows = [];
    return () => vi.useRealTimers();
  });

  it("groups the reader's own as late, today and next, with their numbers", async () => {
    rows = [
      followUp("ontem", -1),
      followUp("hoje", 0),
      followUp("amanha", 1),
      followUp("do-caio", 0, { assignee: { id: caio, name: "Caio Teste" } }),
    ];
    const asked = serveFollowUps(() => rows);
    open();
    expect(within(await group("Atrasados (1)")).getByText("Ação ontem")).toBeInTheDocument();
    expect(within(await group("Hoje (1)")).getByText("Ação hoje")).toBeInTheDocument();
    expect(within(await group("Próximos (1)")).getByText("Ação amanha")).toBeInTheDocument();
    expect(screen.queryByText("Ação do-caio")).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "De quem" })).toHaveValue("meus");
    expect(asked.filter((query) => query.get("when")).every((query) => query.get("assignee") === "me")).toBe(true);
    expect(screen.getAllByRole("status").every((status) => status.textContent === "")).toBe(true);
  });

  it.each([
    ["starts with the first customer in an account without any", manager, 0, "Comece pelo primeiro cliente"],
    ["offers a follow-up when there are customers", manager, 1, "Nenhum follow-up"],
    ["does not offer to register to who only reads", ["customer:read"], 0, "Nenhum follow-up"],
  ])("%s", async (_, permissions, total, title) => {
    serveFollowUps(() => rows);
    server.use(
      http.get("*/api/contacts", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total } })),
    );
    open(undefined, permissions);
    expect(await screen.findByText(title)).toBeInTheDocument();
    if (title === "Nenhum follow-up") return;
    expect(screen.getByRole("link", { name: "Cadastrar cliente" })).toHaveAttribute("href", "/clientes?novo=1");
  });

  it("calls the customer of a follow-up", async () => {
    const contact = { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000" };
    serveFollowUps(() => [followUp("hoje", 0, { contact })]);
    open();
    const link = within(await group("Hoje (1)")).getByRole("link", { name: "Ligar: Bia Inventada" });
    expect(link).toHaveAttribute("href", "tel:+5562999990000");
  });

  it.each([
    [1, "1 atrasado, ir para a lista"],
    [45, "45 atrasados, ir para a lista"],
  ])("shows today first, and a line that takes to the %i late", async (count, name) => {
    rows = [...many(count, "velho", -2), followUp("amanha", 1)];
    serveFollowUps(() => rows);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open(undefined, manager, onUrlUpdate);
    const late = await group(`Atrasados (${count})`);
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "Hoje (0)",
      `Atrasados (${count})`,
      "Próximos (1)",
    ]);
    const line = screen.getByRole("button", { name });
    expect(line.compareDocumentPosition(await group("Hoje (0)"))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(line);
    expect(within(late).getByRole("heading")).toHaveFocus();
    expect(onUrlUpdate).not.toHaveBeenCalled();
  });

  it("has no line of late ones when nothing is late", async () => {
    rows = [followUp("hoje", 0)];
    serveFollowUps(() => rows);
    open();
    await group("Hoje (1)");
    expect(screen.queryByRole("button", { name: /atrasado/ })).not.toBeInTheDocument();
  });

  it("keeps in today what its time has passed, which is not late", async () => {
    // It is 12:00 in São Paulo.
    rows = [followUp("velho", -1, { due_time: "18:00" }), followUp("visita", 0, { due_time: "10:00" })];
    serveFollowUps(() => rows);
    open();
    const today = await group("Hoje (1)");
    expect(within(today).getByRole("listitem")).toHaveTextContent("Ação visitaPassou da horaHoje às 10:00");
    const late = await group("Atrasados (1)");
    expect(within(late).getByRole("listitem")).toHaveTextContent("Ação velhoAtrasadoOntem às 18:00");
    expect(screen.getByRole("button", { name: "1 atrasado, ir para a lista" })).toBeInTheDocument();
  });

  it("brings today whole, however many", async () => {
    rows = many(101, "hoje", 0);
    serveFollowUps(() => rows);
    open();
    expect(within(await group("Hoje (101)")).getAllByRole("listitem")).toHaveLength(101);
  });

  it("brings late in pages of 20, with the whole number, without hiding today", async () => {
    rows = [...many(45, "velho", -2), followUp("hoje", 0)];
    const asked = serveFollowUps(() => rows);
    open();
    const late = await group("Atrasados (45)");
    expect(within(late).getAllByRole("listitem")).toHaveLength(20);
    expect(within(await group("Hoje (1)")).getByText("Ação hoje")).toBeInTheDocument();
    expect(asked.filter((query) => query.get("when") === "late")).toHaveLength(1);
    await press("Carregar mais atrasados");
    await waitFor(() => expect(within(late).getAllByRole("listitem")[20]).toHaveFocus());
    await press("Carregar mais atrasados");
    await waitFor(() => expect(actionsOf(late)).toEqual(rows.slice(0, 45).map(({ action }) => action)));
    expect(screen.queryByRole("button", { name: "Carregar mais atrasados" })).not.toBeInTheDocument();
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "De quem" }), "Todos");
    expect(await screen.findByText("46 follow-ups.")).toHaveAttribute("role", "status");
  });

  it("keeps the number and the pages right after completing a late one", async () => {
    rows = many(45, "velho", -2);
    serveFollowUps(() => rows);
    server.use(
      http.post("*/api/follow-ups/:id/complete", ({ params }) => {
        drop(params.id);
        return HttpResponse.json({ data: followUp("velho-3", -2) });
      }),
    );
    open();
    await group("Atrasados (45)");
    await press("Carregar mais atrasados");
    await screen.findByText("Ação velho-39");
    await press("Concluir: Ação velho-3");
    await screen.findByRole("dialog");
    await press("Concluir");
    const late = await group("Atrasados (44)");
    expect(actionsOf(late)).toEqual(rows.slice(0, 40).map(({ action }) => action));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Carregar mais atrasados");
    await waitFor(() => expect(actionsOf(late)).toEqual(rows.map(({ action }) => action)));
  });

  it("moves a postponed late one to next, and the pages of late follow", async () => {
    rows = many(25, "velho", -2);
    serveFollowUps(() => rows);
    server.use(
      http.put("*/api/follow-ups/:id", async ({ request, params }) => {
        const { due_on } = (await request.json()) as { due_on: string };
        rows = rows.map((row) => (row.id === params.id ? { ...row, due_on } : row));
        return HttpResponse.json({ data: rows[0] });
      }),
    );
    open();
    await group("Atrasados (25)");
    await press("Editar: Ação velho-0");
    await screen.findByRole("dialog");
    await press("Amanhã");
    await press("Salvar");
    const late = await group("Atrasados (24)");
    expect(within(await group("Próximos (1)")).getByText("Ação velho-0")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Carregar mais atrasados");
    await waitFor(() => expect(actionsOf(late)).toEqual(rows.slice(1).map(({ action }) => action)));
  });

  describe.each([
    ["late", "Atrasados", "Carregar mais atrasados", -2],
    ["next", "Próximos", "Carregar mais", 3],
  ] as const)("more of %s, after a removal", (when, title, more, days) => {
    const answers = { failing: false, held: [] as (() => void)[], holds: false };
    const answerAll = () => answers.held.splice(0).forEach((answer) => answer());
    const shows = (count: number) => async () =>
      expect(actionsOf(await group(`${title} (${rows.length})`))).toEqual(rows.slice(0, count).map(({ action }) => action));

    beforeEach(async () => {
      Object.assign(answers, { failing: false, held: [], holds: false });
      rows = many(45, "item", days);
      serveFollowUps(() => rows);
      server.use(
        http.get("*/api/follow-ups", async ({ request }) => {
          if (new URL(request.url).searchParams.get("when") !== when) return;
          if (answers.holds) await new Promise<void>((resolve) => answers.held.push(resolve));
          if (answers.failing) return HttpResponse.json({}, { status: 404 });
        }),
        http.delete("*/api/follow-ups/:id", ({ params }) => {
          drop(params.id);
          return HttpResponse.json({ data: followUp("item-0", days) });
        }),
      );
      open();
      await group(`${title} (45)`);
      if (when === "next") await press("Mostrar mais 15");
    });

    const removeFirst = async () => {
      await remove(rows[0].action);
    };

    it("says that it is loading while the list is read again, only when asked for more", async () => {
      answers.holds = true;
      await removeFirst();
      await waitFor(() => expect(answers.held).toHaveLength(1));
      expect(screen.getByRole("button", { name: more })).toHaveAttribute("aria-disabled", "false");
      await press(more);
      expect(screen.getByRole("button", { name: "Carregando…" })).toHaveAttribute("aria-disabled", "true");
      answers.holds = false;
      answerAll();
      await waitFor(shows(40));
      expect(screen.getByRole("button", { name: more })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Carregando…" })).not.toBeInTheDocument();
    });

    it("says that it could not bring more when the list fails again, and tries again", async () => {
      answers.failing = true;
      await removeFirst();
      await screen.findByText("Não foi possível atualizar sua agenda.");
      await press(more);
      const failure = (await screen.findByText("Não foi possível carregar mais.")).closest<HTMLElement>("[role=alert]")!;
      expect(screen.queryByRole("button", { name: more })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Carregando…" })).not.toBeInTheDocument();
      answers.failing = false;
      await userEvent.click(within(failure).getByRole("button", { name: "Tentar novamente" }));
      await waitFor(shows(40));
      expect(screen.queryByText(/Não foi possível/)).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: more })).toBeInTheDocument();
    });

    it("keeps the click when another reading takes the place of the one it waits for", async () => {
      answers.holds = true;
      await removeFirst();
      await waitFor(() => expect(answers.held).toHaveLength(1));
      await press(more);
      await removeFirst();
      await waitFor(() => expect(answers.held).toHaveLength(2));
      expect(screen.getByRole("button", { name: "Carregando…" })).toBeInTheDocument();
      answers.holds = false;
      answerAll();
      await waitFor(shows(40));
    });

    it("keeps the click when a reading takes the place of the next page", async () => {
      answers.holds = true;
      await press(more);
      await waitFor(() => expect(answers.held).toHaveLength(1));
      await removeFirst();
      await waitFor(() => expect(answers.held).toHaveLength(2));
      expect(screen.getByRole("button", { name: "Carregando…" })).toBeInTheDocument();
      answers.holds = false;
      answerAll();
      await waitFor(shows(40));
    });

    it("forgets the click when the person changes", async () => {
      answers.holds = true;
      await removeFirst();
      await waitFor(() => expect(answers.held).toHaveLength(1));
      await press(more);
      answers.holds = false;
      const person = screen.getByRole("combobox", { name: "De quem" });
      await userEvent.selectOptions(person, "Todos");
      await group(`${title} (44)`);
      answerAll();
      await new Promise((resolve) => setTimeout(resolve, 100));
      await shows(when === "next" ? 5 : 20)();
      expect(person).toHaveFocus();
      expect(screen.getByRole("button", { name: when === "next" ? "Mostrar mais 15" : more })).toBeInTheDocument();
    });
  });

  it("shows five of next, then the rest of the 20, then pages, with the focus on the first new one", async () => {
    rows = [followUp("velho", -2), ...Array.from({ length: 25 }, (_, index) => followUp(`novo-${index}`, 3))];
    serveFollowUps(() => rows);
    open();
    const next = await group("Próximos (25)");
    expect(within(next).getAllByRole("listitem")).toHaveLength(5);
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => callback());
    await press("Mostrar mais 15");
    await waitFor(() => expect(within(next).getAllByRole("listitem")[5]).toHaveFocus());
    expect(within(next).getAllByRole("listitem")).toHaveLength(20);
    await press("Carregar mais");
    await waitFor(() => expect(within(next).getAllByRole("listitem")[20]).toHaveFocus());
    expect(within(next).getAllByRole("listitem")).toHaveLength(25);
    expect(screen.queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
  });

  it("filters by person in the address, keeps the focus and says the result", async () => {
    rows = [followUp("minha", 0), followUp("do-caio", 0, { assignee: { id: caio, name: "Caio Teste" } })];
    serveFollowUps(() => rows);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open(undefined, manager, onUrlUpdate);
    await screen.findByRole("option", { name: "Caio Teste" });
    const person = screen.getByRole("combobox", { name: "De quem" });
    await userEvent.selectOptions(person, "Caio Teste");
    expect(await screen.findByText("Ação do-caio")).toBeInTheDocument();
    expect(screen.queryByText("Ação minha")).not.toBeInTheDocument();
    expect(screen.getByText("1 follow-up.")).toHaveAttribute("role", "status");
    expect(person).toHaveFocus();
    expect(onUrlUpdate).toHaveBeenLastCalledWith(expect.objectContaining({ queryString: `?ver=follow-ups&responsavel=${caio}` }));
    await userEvent.selectOptions(person, "Todos");
    expect(await screen.findByText("2 follow-ups.")).toBeInTheDocument();
  });

  it("sends what the sheet had when it opened, after the list was read again behind it", async () => {
    rows = [followUp("hoje", 0, { due_time: "14:30" })];
    serveFollowUps(() => rows);
    const saved = vi.fn();
    server.use(
      http.put("*/api/follow-ups/:id", async ({ request }) => {
        saved(await request.json());
        return HttpResponse.json({ data: rows[0] });
      }),
    );
    const { client } = open();
    await group("Hoje (1)");
    await press("Editar: Ação hoje");
    const sheet = within(await screen.findByRole("dialog", { name: "Editar follow-up" }));
    await userEvent.type(sheet.getByLabelText("O que fazer?"), " cedo");
    rows = [{ ...rows[0]!, action: "Mudou no celular", due_time: "09:00" }];
    await act(() => client.invalidateQueries({ queryKey: followUpsKey }));
    // The list behind did change; the sheet did not.
    expect(await screen.findByText("Mudou no celular")).toBeInTheDocument();
    expect(sheet.getByLabelText("O que fazer?")).toHaveValue("Ação hoje cedo");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(saved).toHaveBeenCalledOnce());
    expect(saved.mock.calls[0]?.[0]).toMatchObject({
      action: "Ação hoje cedo",
      seen: { action: "Ação hoje", due_time: "14:30", assignee_id: ana },
    });
  });

  it("hands over what was left by who is gone", async () => {
    rows = [followUp("sobrou", -1, { assignee: null, due_time: "14:30", deal: { id: "negocio" } })];
    serveFollowUps(() => rows);
    const saved = vi.fn();
    server.use(
      http.put("*/api/follow-ups/:id", async ({ request, params }) => {
        saved(await request.json());
        drop(params.id);
        return HttpResponse.json({ data: followUp("sobrou", -1) });
      }),
    );
    open("?ver=follow-ups&responsavel=sem-responsavel");
    expect(await screen.findByText("Estes follow-ups eram de quem saiu da conta.")).toBeInTheDocument();
    expect(await screen.findByRole("option", { name: "Sem responsável (1)" })).toBeInTheDocument();
    await press("Passar para…: Ação sobrou");
    const sheet = await screen.findByRole("dialog", { name: "Passar follow-up" });
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByText("Escolha o responsável.")).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("radio", { name: "Caio Teste" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Follow-up passado para Caio Teste.")).toBeInTheDocument();
    const seen = {
      action: "Ação sobrou",
      due_on: businessDate(-1),
      due_time: "14:30",
      assignee_id: null,
      contact_id: "bia",
      deal_id: "negocio",
    };
    expect(saved).toHaveBeenCalledWith({ ...seen, assignee_id: caio, seen });
    await waitFor(() => expect(screen.getByRole("region", { name: "Follow-ups" })).toHaveFocus());
    await press("Limpar filtros");
    expect(screen.getByRole("combobox", { name: "De quem" })).toHaveFocus();
    expect(await screen.findByText("Nenhum follow-up")).toBeInTheDocument();
  });

  it("in an agency, says that who stopped seeing the customer also leaves follow-ups", async () => {
    rows = [followUp("sobrou", 0, { assignee: null })];
    serveFollowUps(() => rows);
    open("?ver=follow-ups&responsavel=sem-responsavel", manager, undefined, "agency");
    expect(
      await screen.findByText("Estes follow-ups eram de quem saiu da conta ou deixou de ver o cliente ou o negócio."),
    ).toBeInTheDocument();
    await press("Passar para…: Ação sobrou");
    expect(await screen.findByRole("radiogroup", { name: "Passar para" })).toHaveAccessibleDescription(
      "Só quem já vê este cliente.",
    );
  });

  it("does not ask whose they are to who works alone, until there is somebody else or something left", async () => {
    serveMembers([member(ana, "Ana Exemplo", true)]);
    rows = [followUp("hoje", 0)];
    serveFollowUps(() => rows);
    const alone = open();
    await group("Hoje (1)");
    await waitFor(() => expect(alone.client.isFetching()).toBe(0));
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    alone.unmount();
    rows = [followUp("hoje", 0), followUp("sobrou", 0, { assignee: null })];
    open();
    expect(await screen.findByRole("option", { name: "Sem responsável (1)" })).toBeInTheDocument();
  });

  it("asks whose they are in an agency of one, and when the people cannot be read", async () => {
    serveMembers([member(ana, "Ana Exemplo", true)]);
    serveFollowUps(() => rows);
    const agency = open(undefined, manager, undefined, "agency");
    expect(screen.getByRole("combobox", { name: "De quem" })).toHaveValue("meus");
    agency.unmount();
    server.use(http.get("*/api/members", () => HttpResponse.json({}, { status: 500 })));
    open();
    expect(await screen.findByRole("combobox", { name: "De quem" })).toHaveValue("meus");
  });

  it("asks whose they are when what was left without anybody cannot be counted", async () => {
    serveMembers([member(ana, "Ana Exemplo", true)]);
    serveFollowUps(() => rows);
    server.use(
      http.get("*/api/follow-ups", ({ request }) =>
        new URL(request.url).searchParams.get("assignee") === "nobody" ? HttpResponse.json({}, { status: 500 }) : undefined,
      ),
    );
    open();
    expect(await screen.findByRole("option", { name: "Sem responsável" })).toBeInTheDocument();
  });

  it("keeps the field that brought who works alone back to the own ones", async () => {
    serveMembers([member(ana, "Ana Exemplo", true)]);
    rows = [followUp("hoje", 0)];
    serveFollowUps(() => rows);
    open("?ver=follow-ups&responsavel=todos");
    await group("Hoje (1)");
    const person = screen.getByRole("combobox", { name: "De quem" });
    await userEvent.selectOptions(person, "Meus");
    await group("Hoje (1)");
    expect(person).toHaveFocus();
  });

  it("offers what has no one in charge only to who manages", async () => {
    rows = [followUp("sobrou", 0, { assignee: null })];
    const asked = serveFollowUps(() => rows);
    open("?ver=follow-ups&responsavel=sem-responsavel", ["customer:read"]);
    expect(await screen.findByText("Nenhum follow-up")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "De quem" })).toHaveValue("meus");
    expect(screen.queryByRole("option", { name: /Sem responsável/ })).not.toBeInTheDocument();
    expect(asked.some((query) => query.get("assignee") === "nobody")).toBe(false);
  });

  it("completes, and the focus survives the group that disappears", async () => {
    rows = [followUp("ontem", -1), followUp("hoje", 0)];
    serveFollowUps(() => rows);
    const completed = vi.fn();
    server.use(
      http.post("*/api/follow-ups/:id/complete", async ({ request, params }) => {
        completed(await request.json());
        drop(params.id);
        return HttpResponse.json({ data: followUp("ontem", -1) });
      }),
    );
    open();
    await group("Atrasados (1)");
    await press("Concluir: Ação ontem");
    await userEvent.type(await screen.findByLabelText("Como foi? (opcional)"), "Atendeu");
    await press("Concluir");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(completed).toHaveBeenCalledWith({ kind: "note", text: "Atendeu" });
    expect(screen.queryByRole("region", { name: /Atrasados/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /atrasado/ })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("region", { name: "Follow-ups" })).toHaveFocus());
    expect(screen.getAllByRole("status").every((status) => status.textContent === "")).toBe(true);
  });

  it.each([
    ["the heading of Hoje, which stays", () => [followUp("hoje", 0), followUp("amanha", 1)], "heading", "Hoje (0)"],
    ["the list, when it was the last one of all", () => [followUp("hoje", 0)], "region", "Follow-ups"],
  ])("moves the focus from the only one of today to %s", async (_, items, role, name) => {
    rows = items();
    serveFollowUps(() => rows);
    server.use(
      http.delete("*/api/follow-ups/:id", ({ params }) => {
        drop(params.id);
        return HttpResponse.json({ data: followUp("hoje", 0) });
      }),
    );
    open();
    await group("Hoje (1)");
    await remove("Ação hoje");
    await waitFor(() => expect(screen.getByRole(role, { name })).toHaveFocus());
  });

  it.each([
    ["its customer", "contacts", {}],
    ["only its deal", "deals", { deal: { id: "venda", property_title: "Casa Inventada" } }],
  ])("does not say that one was removed when %s is not seen any more", async (_, gone, more) => {
    rows = [followUp("hoje", 0, more)];
    serveFollowUps(() => rows);
    server.use(
      http.delete("*/api/follow-ups/:id", ({ params }) => {
        drop(params.id);
        server.use(
          http.get(`*/api/${gone}/:id`, () => new HttpResponse(null, { status: 404 })),
          http.get("*/api/contacts/:id", ({ params }) => HttpResponse.json({ data: { id: params.id } })),
        );
        return HttpResponse.error();
      }),
    );
    open();
    await group("Hoje (1)");
    await remove("Ação hoje");
    expect(await screen.findByText(/^Não deu para confirmar se o follow-up “Ação hoje” foi removido\./)).toBeInTheDocument();
    expect(screen.queryByText("Follow-up removido.")).not.toBeInTheDocument();
  });

  it("removes one whose answer was lost, once it is not among the open ones, and still undoes it", async () => {
    rows = [followUp("hoje", 0)];
    serveFollowUps(() => rows);
    server.use(
      http.delete("*/api/follow-ups/:id", ({ params }) => {
        drop(params.id);
        return HttpResponse.error();
      }),
      http.get("*/api/contacts/:id", ({ params }) => HttpResponse.json({ data: { id: params.id } })),
    );
    open();
    await group("Hoje (1)");
    await remove("Ação hoje");
    expect(await screen.findByText("Follow-up removido.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Desfazer" })).toBeInTheDocument();
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
  });

  it("removes also when the list was read again, and the row changed place, behind the sheet", async () => {
    rows = [followUp("ontem", -1)];
    serveFollowUps(() => rows);
    const removed = vi.fn();
    server.use(
      http.delete("*/api/follow-ups/:id", ({ params }) => {
        removed(params.id);
        drop(params.id);
        return HttpResponse.json({ data: followUp("ontem", 3) });
      }),
    );
    const { client } = open();
    await group("Atrasados (1)");
    await press("Editar: Ação ontem");
    await screen.findByRole("button", { name: "Remover follow-up" });
    rows = [followUp("ontem", 3)];
    await client.invalidateQueries();
    await waitFor(() => expect(screen.queryByText("Atrasado")).not.toBeInTheDocument());
    await press("Remover follow-up");
    await press("Remover");
    expect(await screen.findByText("Follow-up removido.")).toBeInTheDocument();
    expect(removed).toHaveBeenCalledWith("ontem");
    await waitFor(() => expect(screen.getByRole("region", { name: "Follow-ups" })).toHaveFocus());
  });

  it("offers a new one, not to clear filters, when nobody has any", async () => {
    serveFollowUps(() => rows);
    open("?ver=follow-ups&responsavel=todos");
    expect(await screen.findByText("Nenhum follow-up")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();
  });

  it("reloads when someone else already completed it", async () => {
    rows = [followUp("ontem", -1)];
    serveFollowUps(() => rows);
    server.use(
      http.post("*/api/follow-ups/:id/complete", ({ params }) => {
        drop(params.id);
        return HttpResponse.json({ error: { code: "conflict", message: "Conflito" } }, { status: 409 });
      }),
    );
    open();
    await group("Atrasados (1)");
    await press("Concluir: Ação ontem");
    await screen.findByRole("dialog");
    await press("Concluir");
    expect(await screen.findByText("Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhum follow-up")).toBeInTheDocument();
  });

  it("creates one for a customer found by document, with only the open deals", async () => {
    serveFollowUps(() => rows);
    const [searched, created] = [vi.fn(), vi.fn()];
    server.use(
      http.post("*/api/contacts/searches", async ({ request }) => {
        searched(await request.json());
        return pageOf(request, [{ id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", profiles: [] }]);
      }),
      http.get("*/api/deals", ({ request }) => {
        expect(new URL(request.url).searchParams.get("contact_id")).toBe("bia");
        return pageOf(request, [
          { id: "aberto", stage_id: "visita", property_title: "Casa Aberta" },
          { id: "fechado", stage_id: "fechado", property_title: "Casa Fechada" },
        ]);
      }),
      http.get("*/api/stages", () =>
        HttpResponse.json({
          data: [
            { id: "visita", kind: "open", name: "Visita" },
            { id: "fechado", kind: "closed", name: "Fechado" },
          ],
        }),
      ),
      http.post("*/api/follow-ups", async ({ request }) => {
        created(await request.json());
        rows = [followUp("criado", 1)];
        return HttpResponse.json({ data: rows[0] }, { status: 201 });
      }),
    );
    open(undefined, [...manager, "customer:document"]);
    await screen.findByText("Nenhum follow-up");
    await userEvent.click(screen.getAllByRole("button", { name: "Novo follow-up" })[0]);
    await userEvent.type(await screen.findByLabelText("O que fazer?"), "Marcar visita");
    await press("Amanhã");
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar cliente" }), "529.982.247-25");
    await userEvent.click(await screen.findByRole("button", { name: /Bia Inventada/ }));
    expect(searched).toHaveBeenCalledWith({ document: "529.982.247-25", per_page: 5 });
    await userEvent.selectOptions(await screen.findByLabelText("Negócio (opcional)"), await screen.findByRole("option", { name: "Casa Aberta" }));
    expect(screen.queryByRole("option", { name: "Casa Fechada" })).not.toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText(`Follow-up salvo. Ele aparece no Início em ${formatDay(businessDate(1))}.`)).toBeInTheDocument();
    expect(created).toHaveBeenCalledWith({
      action_id: expect.any(String),
      action: "Marcar visita",
      due_on: businessDate(1),
      due_time: null,
      assignee_id: ana,
      contact_id: "bia",
      deal_id: "aberto",
    });
    expect(await screen.findByText("Ação criado")).toBeInTheDocument();
  }, 20_000);

  it("fails as a whole and tries again", async () => {
    let fails = true;
    server.use(
      http.get("*/api/follow-ups", ({ request }) =>
        fails
          ? HttpResponse.json({}, { status: 500 })
          : pageOf(request, request.url.includes("when=today") ? [followUp("hoje", 0)] : []),
      ),
    );
    open(undefined, ["customer:read"]);
    expect(await screen.findByText("Não foi possível carregar sua agenda.")).toBeInTheDocument();
    fails = false;
    await press("Tentar novamente");
    expect(screen.getByRole("region", { name: "Follow-ups" })).toHaveFocus();
    expect(await screen.findByRole("region", { name: "Hoje (1)" })).toBeInTheDocument();
  });

  it("is closed to who cannot read customers", () => {
    open(undefined, ["finance:access"]);
    expect(screen.getByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows the birthdays by day, with February 29 in a common year", async () => {
    serveFollowUps(() => rows);
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) =>
        pageOf(request, [
          birthday("a", 0),
          birthday("b", 1, { turns: 1 }),
          birthday("c", 40, { birthday_on: "2027-02-28", birth_date: "2000-02-29", turns: 27 }),
        ]),
      ),
    );
    open("?ver=aniversarios");
    expect(await group("Hoje")).toHaveTextContent("Cliente a(62) 99999-0000faz 42 anos");
    expect(await group("Amanhã")).toHaveTextContent("faz 1 ano");
    expect(await group("28/02, domingo")).toHaveTextContent("faz 27 anosnasceu em 29/02");
    expect(screen.getByRole("link", { name: "Cliente a" })).toHaveAttribute("href", "/clientes/a");
    expect(screen.getByRole("link", { name: "Aniversários" })).toHaveAttribute("aria-current", "page");
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  });

  it("says when there is no birthday, and when they fail", async () => {
    serveFollowUps(() => rows);
    let status = 500;
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) =>
        status === 500 ? HttpResponse.json({}, { status }) : pageOf(request, []),
      ),
    );
    open("?ver=aniversarios");
    await screen.findByText("Não foi possível carregar sua agenda.");
    status = 200;
    await press("Tentar novamente");
    expect(await screen.findByText("Nenhum aniversário nos próximos 30 dias")).toBeInTheDocument();
  });
});
