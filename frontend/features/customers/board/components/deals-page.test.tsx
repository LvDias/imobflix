import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { changeNotSaved } from "@/components/shared/messages";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { server } from "@/test/server";
import { currentUserKey } from "@/lib/session";
import type { Column } from "../api/use-deals";
import { DealsPage, type EndingRequest } from "./deals-page";
import { findSpot, moveCard } from "./moves";
import { column, deal } from "./test-support";

const push = vi.fn();
vi.mock("next/navigation", async (original) => ({ ...(await original()), useRouter: () => ({ push }) }));

const labelId = "0193e0a0-0000-7000-8000-0000000000e1";
let columns: Column[];
let placed: Record<string, unknown>[];
let refusal: { status: number; code: string; message: string } | undefined;
const asked: string[] = [];

const error = ({ status, code, message }: NonNullable<typeof refusal>) =>
  HttpResponse.json({ error: { code, message, field: null } }, { status });

function serve() {
  serveMembers([member("0193e0a0-0000-7000-8000-00000000000c", "Caio Teste"), member("ana", "Ana Exemplo", true)]);
  server.use(
    http.get("*/api/stages", () => HttpResponse.json({ data: columns.map(({ stage }) => stage) })),
    http.get("*/api/labels", () =>
      HttpResponse.json({ data: [{ id: labelId, name: "Urgente", color: "red", contacts: 0, deals: 1 }] }),
    ),
    http.get("*/api/deals/board", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: columns.map(({ stage, total, deals }) => ({ stage, total, deals: deals.slice(0, 30) })) });
    }),
    http.get("*/api/deals", ({ request }) => {
      const query = new URL(request.url).searchParams;
      asked.push(`?${query}`);
      const rows = columns.flatMap(({ deals }) => deals).filter(({ stage_id }) => !query.get("stage_id") || stage_id === query.get("stage_id"));
      const [page, per_page] = [Number(query.get("page")), Number(query.get("per_page"))];
      return HttpResponse.json({
        data: rows.slice((page - 1) * per_page, page * per_page),
        meta: { page, per_page, total: rows.length },
        counts: { open: rows.length, closed: 0 },
      });
    }),
    http.post("*/api/deals/:id/place", async ({ request, params }) => {
      const body = (await request.json()) as { stage_id: string; place: string; after_deal_id?: string };
      placed.push({ id: params.id, ...body });
      if (refusal) return error(refusal);
      const id = String(params.id);
      const others = columns.find(({ stage }) => stage.id === body.stage_id)!.deals.filter((card) => card.id !== id);
      const index =
        body.place === "first"
          ? 0
          : body.place === "last"
            ? others.length
            : others.findIndex((card) => card.id === body.after_deal_id) + 1;
      columns = moveCard(columns, id, { stageId: body.stage_id, index });
      return HttpResponse.json({ data: { id, version: 2, stage_id: body.stage_id } });
    }),
  );
}

function open(
  searchParams = "",
  { permissions = ["customer:read", "customer:write", "deal:close"], kind, EndingSheet, onUrlUpdate }: {
    permissions?: string[];
    kind?: "individual" | "agency";
    EndingSheet?: React.ComponentType<EndingRequest>;
    onUrlUpdate?: OnUrlUpdateFunction;
  } = {},
) {
  return renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <PageLeftBehind>
        <DealsPage EndingSheet={EndingSheet} />
      </PageLeftBehind>
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    kind,
  );
}

const stageRegion = (name: string) => screen.findByRole("region", { name });
const names = (region: HTMLElement) => within(region).queryAllByRole("link", { name: /^Cliente/ }).map((link) => link.textContent);
async function fill(field: HTMLElement, text: string) {
  await userEvent.click(field);
  await userEvent.paste(text);
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });

describe("DealsPage", () => {
  beforeEach(() => {
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    Element.prototype.scrollIntoView = () => {};
    columns = [
      column("novo", "new", [deal("a", "novo"), deal("b", "novo"), deal("c", "novo")], "Novo"),
      column("visita", "open", [deal("d", "visita")], "Visita"),
      column("fechado", "closed", [deal("e", "fechado")], "Fechado"),
      column("perdido", "lost", [], "Perdido"),
    ];
    placed = [];
    refusal = undefined;
    asked.length = 0;
    serve();
    return () => void toast.dismiss();
  });

  it("shows what a card says, with late and stopped in words", async () => {
    columns[0]!.deals[0] = deal("a", "novo", {
      property_title: "Casa Exemplo",
      value_cents: 35000000,
      is_late: true,
      stopped_days: 9,
      labels: ["1", "2", "3", "4", "5"].map((id) => ({ id, name: `Etiqueta ${id}`, color: "blue" })),
      checklist: { done: 3, total: 7 },
      assignees: [{ id: "ana", name: "Ana Exemplo" }],
    });
    open();
    const card = within((await stageRegion("Novo")).querySelector<HTMLElement>('[data-deal="a"]')!);
    for (const text of ["Atrasado", "Parado há 9 dias", "Casa Exemplo", "R$ 350.000", "Sem próxima ação", "e mais 2 etiquetas", "3 de 7 itens feitos", "Responsável: Ana Exemplo"]) {
      expect(card.getByText(text)).toBeInTheDocument();
    }
    expect(card.getByRole("link")).toHaveAttribute("href", "/negocios/a");
    expect(screen.getByRole("link", { name: "Agenda" })).toHaveAttribute("href", "/agenda");
    expect(screen.queryByRole("navigation", { name: "Funil" })).not.toBeInTheDocument();
  });

  it.each([
    ["who may change them", ["customer:read", "customer:write", "workspace:write"], 1],
    ["nobody else", ["customer:read", "customer:write"], 0],
  ])("leads to the stages of the account for %s", async (_, permissions, links) => {
    open("", { permissions });
    await screen.findByRole("link", { name: "Cliente a" });
    const found = screen.queryAllByRole("link", { name: "Editar etapas" });
    expect(found).toHaveLength(links);
    for (const link of found) expect(link).toHaveAttribute("href", "/configuracoes/funil#etapas");
  });

  it.each(["", "?ver=lista"])("says after the next action that its time has passed today, and not that it is late, at %o", async (address) => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    onTestFinished(() => void vi.useRealTimers());
    const visit = (due_time: string) => ({ id: due_time, action: "Visita", due_on: "2026-12-22", due_time });
    columns = [
      column("novo", "new", [
        deal("a", "novo", { next_action: visit("11:59:00") }),
        deal("b", "novo", { next_action: visit("12:00:00") }),
      ], "Novo"),
      column("fechado", "closed", [deal("e", "fechado", { closed_on: "2026-12-20", next_action: visit("10:00:00") })], "Fechado"),
      column("perdido", "lost", [deal("f", "perdido", { loss_reason: "price", next_action: visit("10:00:00") })], "Perdido"),
    ];
    open(address);
    await screen.findAllByRole("link", { name: "Cliente a" });
    const card = document.querySelector<HTMLElement>('li[data-deal="a"]')!;
    expect(card).toHaveTextContent("VisitaHoje às 11:59 · Passou da hora");
    expect(card.outerHTML).not.toContain("border-l-");
    // In the list, the table has it once more.
    expect(screen.getAllByText("Passou da hora")).toHaveLength(address ? 2 : 1);
    expect(screen.queryByText("Atrasado")).not.toBeInTheDocument();
  });

  it.each(["", "?ver=lista"])("says nothing of a property that is not there, nor of the only person in charge, at %o", async (address) => {
    const me = { id: "pessoa-ana", name: "Ana Exemplo" };
    const cards = (assignees: { id: string; name: string }[]) =>
      columns.map((shown) => ({ ...shown, deals: shown.deals.map((card) => ({ ...card, assignees })) }));
    columns = cards([me]);
    const { unmount } = open(address);
    const card = async () => {
      await screen.findAllByRole("link", { name: "Cliente a" });
      return within(document.querySelector<HTMLElement>('li[data-deal="a"]')!);
    };
    const alone = await card();
    await waitFor(() => expect(alone.queryByText(/^Responsável:/)).not.toBeInTheDocument());
    expect(alone.getByText("Sem próxima ação")).toBeInTheDocument();
    expect(alone.queryByText("Imóvel não informado")).not.toBeInTheDocument();
    unmount();
    // One deal of somebody else, and every card says whose it is.
    columns[1]!.deals[0]!.assignees = [{ id: "caio", name: "Caio Teste" }];
    const { unmount: leave } = open(address);
    expect((await card()).getByText("Responsável: Ana Exemplo")).toBeInTheDocument();
    leave();
    columns = cards([]);
    open(address);
    expect((await card()).getByText("Sem responsável")).toBeInTheDocument();
  });

  describe("with a rental funnel", () => {
    const rental = (id: string, kind: "new" | "open" | "closed" | "lost", name: string, deals: ReturnType<typeof deal>[] = []) => {
      const made = column(id, kind, deals, name);
      return { ...made, stage: { ...made.stage, funnel: "rent" as const } };
    };
    const turnOn = ({ client }: ReturnType<typeof open>) =>
      act(() => client.setQueryData(currentUserKey, (user: object | undefined) => user && { ...user, rent_funnel_enabled: true }));

    beforeEach(() => {
      const rentals = [
        rental("novo-l", "new", "Novo", [deal("r", "novo-l", { funnel: "rent" })]),
        rental("contrato", "open", "Contrato"),
        rental("alugado", "closed", "Alugado"),
        rental("perdido-l", "lost", "Perdido"),
      ];
      const every = [...columns, ...rentals];
      server.use(
        http.get("*/api/stages", () => HttpResponse.json({ data: every.map(({ stage }) => stage) })),
        http.get("*/api/deals/board", ({ request }) => {
          const { search, searchParams } = new URL(request.url);
          asked.push(search);
          const shown = searchParams.get("funnel") === "rent" ? rentals : columns;
          return HttpResponse.json({ data: shown.map(({ stage, total, deals }) => ({ stage, total, deals })) });
        }),
      );
    });

    it("shows sales until the person chooses rentals", async () => {
      open();
      expect(await screen.findByRole("region", { name: "Visita" })).toBeInTheDocument();
      expect(asked.every((search) => !search.includes("funnel"))).toBe(true);
      const choice = within(await screen.findByRole("navigation", { name: "Funil" }));
      expect(choice.getByRole("link", { name: "Vendas" })).toHaveAttribute("aria-current", "true");
      expect(choice.getByRole("link", { name: "Aluguel" })).toHaveAttribute("href", "/negocios?funil=aluguel");
    });

    it("shows the rentals of the address, and offers no stage of the other funnel", async () => {
      open("?funil=aluguel");
      expect(await screen.findByRole("region", { name: "Contrato" })).toBeInTheDocument();
      expect(screen.queryByRole("region", { name: "Visita" })).not.toBeInTheDocument();
      expect(asked).toContain("?funnel=rent");
      await userEvent.click(button("Mover negócio de Cliente r"));
      const sheet = within(await screen.findByRole("dialog"));
      expect(await sheet.findByRole("radio", { name: "Contrato" })).toBeInTheDocument();
      expect(sheet.queryByRole("radio", { name: "Visita" })).not.toBeInTheDocument();
    });

    it("leads to the stages of the funnel that is shown", async () => {
      open("?funil=aluguel", { permissions: ["customer:read", "customer:write", "workspace:write"] });
      await screen.findByRole("region", { name: "Contrato" });
      expect(screen.getByRole("link", { name: "Editar etapas" })).toHaveAttribute("href", "/configuracoes/funil#etapas-de-aluguel");
    });

    it("asks the list for one funnel at a time", async () => {
      open("?ver=lista");
      await waitFor(() => expect(asked.at(-1)).toContain("funnel=sale"));
    });

    it("creates in Novo of the rentals, in the words of a rental", async () => {
      const sent: Record<string, unknown>[] = [];
      server.use(
        http.get("*/api/contacts/:id", () => HttpResponse.json({ data: { id: labelId, name: "Bia Inventada" } })),
        http.post("*/api/deals", async ({ request }) => {
          sent.push((await request.json()) as Record<string, unknown>);
          return HttpResponse.json({ data: { id: "z", version: 1, stage_id: "novo-l" } }, { status: 201 });
        }),
      );
      turnOn(open(`?funil=aluguel&novo=1&cliente=${labelId}`));
      const sheet = within(await screen.findByRole("dialog"));
      await userEvent.click(await sheet.findByRole("radio", { name: "Alugar" }));
      await fill(sheet.getByLabelText("Aluguel por mês em reais (opcional)"), "2.000,00");
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(sent).toHaveLength(1));
      expect(sent[0]).toMatchObject({ stage_id: "novo-l", intent: "buy", value_cents: 200_000 });
    });

    it("keeps the rentals and takes no other after it is turned off", async () => {
      open("?funil=aluguel");
      expect(await screen.findByRole("link", { name: "Cliente r" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Novo negócio" })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /^Adicionar negócio/ })).not.toBeInTheDocument();
    });
  });

  it.each(["", "?ver=lista"])("marks a card that may be repeated, in words, at %o", async (address) => {
    columns[0]!.deals[0] = deal("a", "novo", { possible_duplicate: true });
    open(address);
    await screen.findAllByRole("link", { name: "Cliente a" });
    for (const card of document.querySelectorAll<HTMLElement>("[data-deal]")) {
      expect(within(card).queryAllByText("Pode ser repetido")).toHaveLength(card.dataset.deal === "a" ? 1 : 0);
    }
  });

  it.each(["", "?ver=lista"])("says until when a card is held, and nothing on the others, at %o", async (address) => {
    columns[0]!.deals[0] = deal("a", "novo", { held_until: "2027-01-10" });
    open(address);
    await screen.findAllByRole("link", { name: "Cliente a" });
    for (const card of document.querySelectorAll<HTMLElement>("[data-deal]")) {
      const said = [...card.querySelectorAll("[data-slot=badge]")].filter(({ textContent }) => /^Retido/.test(textContent));
      expect(said.map(({ textContent }) => textContent)).toEqual(card.dataset.deal === "a" ? ["Retido até 10/01/2027"] : []);
    }
  });

  it("moves by keyboard, says each step and keeps the focus on the handle", async () => {
    open();
    const region = await stageRegion("Visita");
    button("Arrastar negócio de Cliente b").focus();
    await userEvent.keyboard(" ");
    expect(screen.getByText("Negócio de Cliente b selecionado. Novo, posição 2 de 3.")).toBeInTheDocument();
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.getByText("Posição 3 de 3.")).toBeInTheDocument();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByText("Visita, posição 1 de 2.")).toBeInTheDocument();
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown} ");
    expect(screen.getByText("Negócio de Cliente b movido para Visita, posição 2 de 2.")).toBeInTheDocument();
    await waitFor(() => expect(names(region)).toEqual(["Cliente d", "Cliente b"]));
    expect(placed).toEqual([{ id: "b", version: 1, stage_id: "visita", place: "after", after_deal_id: "d" }]);
    await waitFor(() => expect(button("Arrastar negócio de Cliente b")).toHaveFocus());
  });

  it("holds a second move of a card until the first is saved, so that it never sends an old version", async () => {
    let answer = () => {};
    server.use(
      http.post("*/api/deals/a/place", async ({ request }) => {
        const body = (await request.json()) as { version: number };
        placed.push(body);
        await new Promise<void>((resolve) => (answer = resolve));
        columns = moveCard(columns, "a", { stageId: "visita", index: 0 });
        columns[1]!.deals[0]!.version = 2;
        return HttpResponse.json({ data: { id: "a", version: 2, stage_id: "visita" } });
      }),
    );
    open();
    const region = await stageRegion("Visita");
    button("Arrastar negócio de Cliente a").focus();
    await userEvent.keyboard(" {ArrowRight} ");
    await waitFor(() => expect(names(region)).toEqual(["Cliente a", "Cliente d"]));
    await waitFor(() => expect(placed).toHaveLength(1));
    await userEvent.keyboard(" ");
    expect(screen.getByText("O movimento anterior ainda está sendo salvo.")).toBeInTheDocument();
    await userEvent.click(button("Mover negócio de Cliente a"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const reads = asked.length;
    answer();
    await waitFor(() => expect(asked.length).toBeGreaterThan(reads));
    await userEvent.click(button("Mover negócio de Cliente a"));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(placed).toHaveLength(1);
  });

  it("cancels with Esc and does not drop where the card is not accepted", async () => {
    open();
    await stageRegion("Visita");
    button("Arrastar negócio de Cliente d").focus();
    await userEvent.keyboard(" {ArrowRight}");
    expect(screen.getByText("Fechado não aceita este cartão.")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByText("Movimento cancelado. O cartão voltou para Visita, posição 1.")).toBeInTheDocument();
    expect(placed).toEqual([]);
    expect(button("Arrastar negócio de Cliente d")).toHaveFocus();
  });

  it("says why Fechado takes no card dropped by keyboard without deal:close", async () => {
    open("", { permissions: ["customer:read", "customer:write"], EndingSheet: () => null });
    await stageRegion("Visita");
    button("Arrastar negócio de Cliente d").focus();
    await userEvent.keyboard(" {ArrowRight} ");
    const reason = await screen.findByText("Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.");
    expect(reason.closest("[aria-live]")).toHaveAttribute("aria-live", "polite");
    expect(screen.getByText("Movimento cancelado. O cartão voltou para Visita, posição 1.")).toBeInTheDocument();
    expect(placed).toEqual([]);
    expect(button("Arrastar negócio de Cliente d")).toHaveFocus();
  });

  describe("before the stages arrive", () => {
    let arrive: (response: Response) => void;
    let reads: number;
    beforeEach(() => {
      reads = 0;
      server.use(
        http.get("*/api/stages", () => {
          reads += 1;
          return new Promise<Response>((resolve) => (arrive = resolve));
        }),
      );
    });
    const stagesArrive = () => arrive(HttpResponse.json({ data: columns.map(({ stage }) => stage) }));

    it.each(["", "?ver=lista"])("opens Mover at once and fills it in when they do, at %o", async (address) => {
      open(address);
      await userEvent.click((await screen.findAllByRole("button", { name: "Mover negócio de Cliente a" }))[0]!);
      const sheet = within(screen.getByRole("dialog", { name: "Mover negócio de Cliente a" }));
      expect(sheet.queryByRole("radio")).not.toBeInTheDocument();
      stagesArrive();
      expect(await sheet.findByRole("radio", { name: "Novo (etapa atual)" })).toBeChecked();
      expect(reads).toBe(1);
    });

    it("stays closed when the person gave up waiting", async () => {
      open();
      await stageRegion("Visita");
      await userEvent.click(button("Mover negócio de Cliente a"));
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(button("Mover negócio de Cliente a")).toHaveFocus());
      await userEvent.click(button("Novo negócio"));
      stagesArrive();
      await waitFor(() => expect(screen.getAllByRole("dialog")).toHaveLength(1));
      expect(screen.getByRole("dialog", { name: "Novo negócio" })).toBeInTheDocument();
    });

    it("offers to try again when they fail", async () => {
      open();
      await stageRegion("Visita");
      await userEvent.click(button("Mover negócio de Cliente a"));
      arrive(HttpResponse.json({ error: { code: "not_found", message: "x", field: null } }, { status: 404 }));
      await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
      await waitFor(() => expect(reads).toBe(2));
      expect(screen.getByRole("heading", { name: "Mover negócio de Cliente a" })).toHaveFocus();
      stagesArrive();
      expect(await screen.findByRole("radio", { name: "Novo (etapa atual)" })).toBeChecked();
    });

    it("still asks for the data when the card is dropped on Fechado", async () => {
      open("", { EndingSheet: ({ ending, deal }) => <p>{`${ending} ${deal.id}`}</p> });
      await stageRegion("Visita");
      button("Arrastar negócio de Cliente d").focus();
      await userEvent.keyboard(" {ArrowRight} ");
      expect(await screen.findByText("close d")).toBeInTheDocument();
    });
  });

  it.each([
    [{ status: 409, code: "conflict", message: "x" }, /mudou em outro lugar/],
    [{ status: 409, code: "refused", message: "Reabra o negócio antes de mover." }, "Reabra o negócio antes de mover."],
    [{ status: 500, code: "internal", message: "x" }, "Não deu para confirmar se o negócio foi movido. Confira a etapa antes de repetir."],
  ])("puts the card back when the API answers %o", async (answer, text) => {
    refusal = answer;
    open();
    const region = await stageRegion("Novo");
    button("Arrastar negócio de Cliente a").focus();
    await userEvent.keyboard(" {ArrowRight} ");
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(names(region)).toEqual(["Cliente a", "Cliente b", "Cliente c"]));
  });

  it("moves by the sheet to the end of the stage, without the stages that do not accept it", async () => {
    open();
    const region = await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    const sheet = within(screen.getByRole("dialog"));
    expect(sheet.getAllByRole("radio").map((radio) => radio.getAttribute("value"))).toEqual(["novo", "visita", "first", "last"]);
    expect(sheet.getByRole("radio", { name: "Novo (etapa atual)" })).toBeChecked();
    await userEvent.click(sheet.getByRole("radio", { name: "Visita" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Último da etapa" }));
    await userEvent.click(sheet.getByRole("button", { name: "Mover" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(placed).toEqual([{ id: "a", version: 1, stage_id: "visita", place: "last" }]);
    expect(names(region)).toEqual(["Cliente d", "Cliente a"]);
    await waitFor(() => expect(button("Mover negócio de Cliente a")).toHaveFocus());
  });

  it("closes the sheet on a conflict and stays open, with the reason, on a failure", async () => {
    refusal = { status: 500, code: "internal", message: "x" };
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    const send = () => userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Mover" }));
    await send();
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    refusal = { status: 404, code: "not_found", message: "x" };
    await send();
    expect(await screen.findByText("Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("reads the board again after a move without an answer, and the second try blames nobody", async () => {
    let isMoved = false;
    server.use(
      http.post("*/api/deals/:id/place", () => {
        if (isMoved) return HttpResponse.json({ error: { code: "conflict", message: "x", field: null } }, { status: 409 });
        isMoved = true;
        return HttpResponse.error();
      }),
    );
    const read = vi.fn();
    server.events.on("request:start", ({ request }) => {
      if (new URL(request.url).pathname === "/api/deals/board") read();
    });
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    const sheet = within(screen.getByRole("dialog"));
    await userEvent.click(sheet.getByRole("radio", { name: "Visita" }));
    read.mockClear();
    await userEvent.click(sheet.getByRole("button", { name: "Mover" }));
    expect(await sheet.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o negócio foi movido. Verifique sua conexão e toque de novo em Mover, sem mudar nada: ele não será movido duas vezes.",
    );
    await waitFor(() => expect(read).toHaveBeenCalled());
    await userEvent.click(sheet.getByRole("button", { name: "Mover" }));
    expect(await screen.findByText("Este negócio mudou em outro lugar. O quadro já mostra a versão atual.")).toBeInTheDocument();
    server.events.removeAllListeners();
  });

  it("gives the reason of a refused move, in the sheet and after it was closed", async () => {
    const { held, release } = heldRequest();
    let late = false;
    server.use(
      http.post("*/api/deals/:id/place", async () => {
        if (late) await held;
        return HttpResponse.json({ error: { code: "refused", message: "Este negócio já foi fechado.", field: null } }, { status: 409 });
      }),
    );
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    const sheet = screen.getByRole("dialog");
    const send = () => userEvent.click(within(sheet).getByRole("button", { name: "Mover" }));
    await send();
    expect(await within(sheet).findByRole("alert")).toHaveTextContent("Este negócio já foi fechado.");
    late = true;
    await send();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    release();
    expect(await screen.findByText("Este negócio já foi fechado.")).toBeInTheDocument();
  });

  it("says that a move failed after its sheet was closed", async () => {
    const { release, fail } = heldRequest();
    server.use(http.post("*/api/deals/:id/place", fail));
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    const title = "Mover negócio";
    await expectFailureAfterDiscarding(screen.getByRole("dialog"), {
      send: "Mover",
      asks: false,
      title,
      release,
      unconfirmed: "Não deu para confirmar se o negócio foi movido. Confira a etapa antes de repetir.",
    });
  });

  it("keeps the sheet of another deal open when a move left behind ends", async () => {
    const { held, release } = heldRequest();
    server.use(
      http.post("*/api/deals/:id/place", async () => {
        await held;
        return HttpResponse.json({ data: { id: "a", version: 2, stage_id: "visita" } });
      }),
    );
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Mover" }));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(button("Mover negócio de Cliente b"));
    await userEvent.click(screen.getByRole("radio", { name: "Visita" }));
    release();
    expect(await screen.findByText(/^Negócio de Cliente a movido/)).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByRole("dialog", { name: "Mover negócio de Cliente b" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Visita" })).toBeChecked();
  });

  it("shows in the sheet too that a move failed while its page was hidden, without saying that it was closed", async () => {
    const { release, fail } = heldRequest();
    server.use(http.post("*/api/deals/:id/place", fail));
    open();
    await stageRegion("Visita");
    await userEvent.click(button("Mover negócio de Cliente a"));
    await userEvent.click(screen.getByRole("radio", { name: "Visita" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Mover" }));
    await hidePage(true);
    release();
    expect(await screen.findByText(/negócio foi movido\. Confira a etapa/)).toBeInTheDocument();
    expect(screen.queryByText(/depois que você fechou/)).not.toBeInTheDocument();
    await hidePage(false);
    const sheet = within(screen.getByRole("dialog"));
    expect(sheet.getByRole("alert")).toHaveTextContent(/^Não deu para confirmar se o negócio foi movido/);
    expect(sheet.getByRole("radio", { name: "Visita" })).toBeChecked();
  });

  it("keeps what was typed when the customer of the address arrives late", async () => {
    let found = false;
    const id = "0193e0a0-0000-7000-8000-0000000000b1";
    server.use(
      http.get("*/api/contacts/:id", () =>
        found ? HttpResponse.json({ data: { id, name: "Bia Inventada" } }) : error({ status: 404, code: "not_found", message: "x" }),
      ),
    );
    open(`?novo=1&cliente=${id}`);
    const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    await userEvent.type(await sheet.findByLabelText("Valor em reais (opcional)"), "350.000");
    expect(sheet.getByLabelText("Imóvel (opcional)")).toHaveAccessibleDescription(
      "Exemplo: Apartamento de 3 quartos, Setor Bueno. Não escreva nome de pessoa: este texto também aparece no Financeiro.",
    );
    // The way of a rental is only for who has the properties.
    expect(sheet.getByRole("radiogroup", { name: "O cliente quer" })).toHaveAccessibleDescription("");
    await userEvent.click(sheet.getByRole("radio", { name: "Vender" }));
    found = true;
    await userEvent.click(sheet.getByRole("button", { name: "Tentar novamente" }));
    expect(await sheet.findByText("Bia Inventada")).toBeInTheDocument();
    expect(sheet.getByLabelText("Valor em reais (opcional)")).toHaveValue("350.000,00");
    expect(sheet.getByRole("radio", { name: "Vender" })).toBeChecked();
  });

  it("says that a new deal failed after being discarded", async () => {
    const { release, fail } = heldRequest();
    server.use(
      http.get("*/api/contacts/:id", ({ params }) => HttpResponse.json({ data: { id: params.id, name: "Bia Inventada" } })),
      http.post("*/api/deals", fail),
    );
    open("?novo=1&cliente=0193e0a0-0000-7000-8000-0000000000b1");
    const sheet = await screen.findByRole("dialog", { name: "Novo negócio" });
    await within(sheet).findByText("Bia Inventada");
    await userEvent.click(within(sheet).getByRole("radio", { name: "Vender" }));
    const unconfirmed = "O envio de “Novo negócio” pode ter sido salvo. Confira em Negócios antes de repetir.";
    await expectFailureAfterDiscarding(sheet, { title: "Novo negócio", release, unconfirmed });
  });

  it("says that a new deal may have been created after a lost answer, and reads the board again", async () => {
    server.use(
      http.get("*/api/contacts/:id", ({ params }) => HttpResponse.json({ data: { id: params.id, name: "Bia Inventada" } })),
      http.post("*/api/deals", () => HttpResponse.error()),
    );
    open("?novo=1&cliente=0193e0a0-0000-7000-8000-0000000000b1");
    const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    await sheet.findByText("Bia Inventada");
    await userEvent.click(sheet.getByRole("radio", { name: "Vender" }));
    const before = asked.length;
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se o negócio foi criado\. Verifique sua conexão e toque de novo em Salvar, sem mudar nada: ele não será criado duas vezes\.$/,
    );
    await waitFor(() => expect(asked.length).toBeGreaterThan(before));

    // Nothing asks about a customer who was already registered.
    const save = sheet.getByRole("button", { name: "Salvar" });
    expect(save).not.toHaveAccessibleDescription();
    await userEvent.type(sheet.getByLabelText(/^Valor/), "1");
    expect(save).toHaveAccessibleDescription(
      "O negócio de antes pode já ter sido criado. Confira em Negócios antes de salvar este.",
    );
    await userEvent.clear(sheet.getByLabelText(/^Valor/));
    expect(save).not.toHaveAccessibleDescription();
  });

  describe("a new deal sent again", () => {
    type Sent = { action_id: string; name?: string; contact_id?: string };
    let sent: Sent[];
    let searches: number;
    let refusals: (() => Response)[];
    const lost = () => HttpResponse.error();
    const bia = { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", reasons: ["whatsapp"] };

    beforeEach(() => {
      sent = [];
      searches = 0;
      server.use(
        http.post("*/api/contacts/matches", () => {
          searches += 1;
          // The first try registered her.
          return HttpResponse.json({ data: searches === 1 ? [] : [bia] });
        }),
        http.get("*/api/contacts", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
        http.post("*/api/deals", async ({ request }) => {
          sent.push((await request.json()) as Sent);
          const refuse = refusals.shift();
          return refuse?.() ?? HttpResponse.json({ data: { id: "n", version: 1, stage_id: "visita" } }, { status: 201 });
        }),
      );
    });

    async function quick() {
      open();
      const region = within(await stageRegion("Visita"));
      await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
      await fill(region.getByLabelText("Nome"), "Bia Inventada");
      await fill(region.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.keyboard("{Enter}");
      return region;
    }

    it("goes as it was after a lost answer, without asking about the person, and the next one has another code", async () => {
      refusals = [() => error({ status: 500, code: "internal", message: "x" }), lost];
      const region = await quick();
      expect(await region.findByRole("alert")).toHaveTextContent(
        /^Não deu para confirmar se o negócio foi criado\. Toque de novo em Adicionar, sem mudar nada: ele não será criado duas vezes\.$/,
      );
      await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
      await waitFor(() => expect(sent).toHaveLength(2));
      await region.findByText(/Verifique sua conexão/);
      await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
      expect(await region.findByText("Negócio de Bia Inventada criado em Visita.")).toBeInTheDocument();
      expect(searches).toBe(1);
      expect(sent[1]).toEqual(sent[0]);
      expect(sent[2]).toEqual(sent[0]);

      await fill(region.getByLabelText("Nome"), "Bia Inventada");
      await fill(region.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.keyboard("{Enter}");
      await userEvent.click(await region.findByRole("button", { name: "É outra pessoa: cadastrar mesmo assim" }));
      await waitFor(() => expect(sent).toHaveLength(4));
      expect(sent[3]).toEqual({ ...sent[0], action_id: expect.any(String) });
      expect(sent[3]!.action_id).not.toBe(sent[0]!.action_id);
    });

    it("is another one once something changed, and asks about the person again", async () => {
      refusals = [lost];
      const region = await quick();
      await region.findByRole("alert");
      await userEvent.type(region.getByLabelText("Nome"), " Souza{Enter}");
      await userEvent.click(await region.findByRole("button", { name: "Usar este cadastro: Bia Inventada" }));
      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[1]).toMatchObject({ contact_id: "bia" });
      expect(sent[1]!.action_id).not.toBe(sent[0]!.action_id);
    });

    it("is still the same one when what was changed was refused and is typed back", async () => {
      server.use(http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })));
      refusals = [lost, () => error({ status: 422, code: "validation", message: "Recusado." })];
      const region = await quick();
      await region.findByRole("alert");
      const name = region.getByLabelText("Nome");
      const add = region.getByRole("button", { name: "Adicionar" });
      expect(add).not.toHaveAccessibleDescription();
      await userEvent.type(name, "s");
      const earlier = "O negócio de antes pode já ter sido criado. Confira em Negócios antes de adicionar este.";
      expect(region.getByText(earlier)).toHaveRole("status");
      expect(add).toHaveAccessibleDescription(earlier);
      await userEvent.type(name, "{Enter}");
      await region.findByText("Recusado.");
      expect(add).toHaveAccessibleDescription(earlier);
      await userEvent.type(name, "{Backspace}");
      expect(add).not.toHaveAccessibleDescription();
      expect(region.queryByText(earlier)).not.toBeInTheDocument();
      await userEvent.type(name, "{Enter}");
      await waitFor(() => expect(sent).toHaveLength(3));
      expect(sent[1]!.action_id).not.toBe(sent[0]!.action_id);
      expect(sent[2]).toEqual(sent[0]);
    });

    it("repeats the person chosen in the list, and not what was typed", async () => {
      searches = 1;
      refusals = [lost];
      const region = await quick();
      await userEvent.click(await region.findByRole("button", { name: "Usar este cadastro: Bia Inventada" }));
      await region.findByRole("alert");
      await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[0]).toMatchObject({ contact_id: "bia" });
      expect(sent[1]).toEqual(sent[0]);
    });

    it("takes a new code after the deal of the first one was removed", async () => {
      refusals = [lost, () => error({ status: 404, code: "not_found", message: "x" })];
      const region = await quick();
      await region.findByText(/Verifique sua conexão/);
      await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
      await waitFor(() => expect(region.queryByText(/Verifique sua conexão/)).not.toBeInTheDocument());
      await region.findByRole("alert");
      await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
      await userEvent.click(await region.findByRole("button", { name: "Usar este cadastro: Bia Inventada" }));
      await waitFor(() => expect(sent).toHaveLength(3));
      expect(sent[1]!.action_id).toBe(sent[0]!.action_id);
      expect(sent[2]!.action_id).not.toBe(sent[0]!.action_id);
    });

    it("does the same in the sheet, which shows why the API refused it", async () => {
      const message = "Este envio já criou um negócio com outros dados. Confira os negócios antes de repetir.";
      refusals = [lost, () => error({ status: 409, code: "refused", message })];
      open();
      await stageRegion("Visita");
      await userEvent.click(button("Novo negócio"));
      const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
      await userEvent.type(await sheet.findByRole("searchbox"), "Bia");
      await userEvent.click(await sheet.findByRole("button", { name: /Cadastrar novo cliente/ }));
      await fill(sheet.getByLabelText("Nome"), " Inventada");
      await fill(sheet.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.click(sheet.getByRole("radio", { name: "Comprar" }));
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      await sheet.findByRole("alert");
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      expect(await sheet.findByText(message)).toBeInTheDocument();
      expect(searches).toBe(1);
      expect(sent[1]).toEqual(sent[0]);
      expect(sheet.getByLabelText("Nome")).toHaveValue("Bia Inventada");
    });
  });

  it("hands closing, losing and reopening to who mounts them", async () => {
    const EndingSheet = ({ ending, deal, stage, onClose }: EndingRequest) => (
      <button onClick={onClose}>{`${ending} ${deal.id} ${stage.id}`}</button>
    );
    open("", { EndingSheet });
    await stageRegion("Visita");
    button("Arrastar negócio de Cliente d").focus();
    await userEvent.keyboard(" {ArrowRight} ");
    await userEvent.click(button("close d fechado"));
    expect(button("Mover negócio de Cliente d").closest("li")!.contains(document.activeElement)).toBe(true);
    button("Arrastar negócio de Cliente e").focus();
    await userEvent.keyboard(" {ArrowLeft} ");
    expect(button("reopen e visita")).toBeInTheDocument();
    expect(placed).toEqual([]);
  });

  it("creates in a column, clears the form and keeps the focus on the name", async () => {
    let body: unknown;
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/deals", async ({ request }) => {
        body = await request.json();
        columns[1] = { ...columns[1]!, total: 2, deals: [deal("n", "visita"), ...columns[1]!.deals] };
        return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "visita" } }, { status: 201 });
      }),
    );
    open();
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    expect(region.getByLabelText("Nome")).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(await region.findByText("Informe o nome.")).toBeInTheDocument();
    await fill(region.getByLabelText("Nome"), "Bia Inventada");
    await fill(region.getByLabelText("WhatsApp"), "62999990000");
    await userEvent.keyboard("{Enter}");
    expect(await region.findByText("Negócio de Bia Inventada criado em Visita.")).toBeInTheDocument();
    expect(body).toEqual({ name: "Bia Inventada", whatsapp: "+5562999990000", stage_id: "visita", intent: "buy", action_id: expect.any(String) });
    await waitFor(() => expect(region.getByLabelText("Nome")).toHaveFocus());
    expect(region.getByLabelText("Nome")).toHaveValue("");
    expect(region.getByLabelText("WhatsApp")).toHaveValue("");
    expect(names(await stageRegion("Visita"))[0]).toBe("Cliente n");
    await userEvent.keyboard("{Escape}");
    expect(region.getByRole("button", { name: "Adicionar negócio em Visita" })).toHaveFocus();
  });

  it("asks before throwing away a person typed in the quick creation", async () => {
    open();
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    await userEvent.type(region.getByLabelText("Nome"), "Bia");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
    expect(region.getByLabelText("Nome")).toHaveValue("Bia");
    await userEvent.click(region.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(region.getByRole("button", { name: "Adicionar negócio em Visita" })).toHaveFocus());
  });

  it.each([
    ["may have been created, after a lost answer", () => HttpResponse.error(), "O envio de “Adicionar negócio” pode ter sido salvo. Confira em Negócios antes de repetir."],
    ["was refused", () => error({ status: 409, code: "refused", message: "Esta etapa não recebe negócios." }), "Esta etapa não recebe negócios."],
  ])("says that the quick creation left during the sending %s", async (_, answer, text) => {
    const { held, release } = heldRequest();
    const sent = vi.fn();
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/deals", async () => {
        sent();
        await held;
        return answer();
      }),
    );
    open();
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    await fill(region.getByLabelText("Nome"), "Bia Inventada");
    await fill(region.getByLabelText("WhatsApp"), "62999990000");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(sent).toHaveBeenCalledOnce());
    await userEvent.click(region.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(region.queryByLabelText("Nome")).not.toBeInTheDocument());
    release();
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("says of the next quick creation that it was not saved, once the one without an answer was", async () => {
    const { held, release } = heldRequest();
    let tries = 0;
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/deals", async () => {
        tries += 1;
        if (tries === 1) return HttpResponse.error();
        if (tries === 2) return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "visita" } }, { status: 201 });
        await held;
        return error({ status: 409, code: "conflict", message: "Mudou." });
      }),
    );
    open();
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    await fill(region.getByLabelText("Nome"), "Bia Inventada");
    await fill(region.getByLabelText("WhatsApp"), "62999990000");
    await userEvent.keyboard("{Enter}");
    await region.findByRole("alert");
    await userEvent.type(region.getByLabelText("Nome"), "{Enter}");
    await waitFor(() => expect(region.getByLabelText("Nome")).toHaveValue(""));
    await fill(region.getByLabelText("Nome"), "Caio Exemplo");
    await fill(region.getByLabelText("WhatsApp"), "62999990001");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(tries).toBe(3));
    await userEvent.click(region.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(region.queryByLabelText("Nome")).not.toBeInTheDocument());
    release();
    expect(await screen.findByText(changeNotSaved)).toBeInTheDocument();
    expect(screen.queryByText(/pode ter sido salvo/)).not.toBeInTheDocument();
  });

  it("creates nothing when the quick creation was left during the search for the person", async () => {
    const { held, release } = heldRequest();
    const searched = vi.fn();
    const answered = vi.fn();
    const sent = vi.fn();
    server.use(
      http.post("*/api/contacts/matches", async () => {
        searched();
        await held;
        answered();
        return HttpResponse.json({ data: [] });
      }),
      http.post("*/api/deals", () => {
        sent();
        return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "visita" } }, { status: 201 });
      }),
    );
    open();
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    await fill(region.getByLabelText("Nome"), "Bia Inventada");
    await fill(region.getByLabelText("WhatsApp"), "62999990000");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(searched).toHaveBeenCalledOnce());
    await userEvent.click(region.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    release();
    await waitFor(() => expect(answered).toHaveBeenCalledOnce());
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(sent).not.toHaveBeenCalled();
  });

  it("in an agency, asks who brought the customer each time one is registered", async () => {
    const bodies: unknown[] = [];
    let matches: unknown[] = [];
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: matches })),
      http.get("*/api/contacts", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
      http.post("*/api/deals", async ({ request }) => {
        bodies.push(await request.json());
        return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "visita" } }, { status: 201 });
      }),
    );
    open("", { kind: "agency" });
    const region = within(await stageRegion("Visita"));
    await userEvent.click(region.getByRole("button", { name: "Adicionar negócio em Visita" }));
    const register = async () => {
      await fill(region.getByLabelText("Nome"), "Bia Inventada");
      await fill(region.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.click(region.getByRole("radio", { name: "Eu trouxe" }));
      await userEvent.click(region.getByRole("button", { name: "Adicionar" }));
    };
    await register();
    expect(await region.findByText("Negócio de Bia Inventada criado em Visita.")).toBeInTheDocument();
    expect(bodies).toEqual([expect.objectContaining({ name: "Bia Inventada", ownership: "me" })]);
    await waitFor(() => expect(region.getByRole("radio", { name: "Eu trouxe" })).not.toBeChecked());

    matches = [{ id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", reasons: ["whatsapp"] }];
    await register();
    await userEvent.click(await region.findByRole("button", { name: /Usar este cadastro/ }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ contact_id: "bia", stage_id: "visita", intent: "buy", action_id: expect.any(String) });
    await userEvent.keyboard("{Escape}");

    matches = [];
    await userEvent.click(button("Novo negócio"));
    const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    const startRegistering = async () => {
      await userEvent.type(await sheet.findByRole("searchbox"), "Dora");
      await userEvent.click(await sheet.findByRole("button", { name: "Cadastrar novo cliente" }, { timeout: 5000 }));
    };
    await startRegistering();
    await userEvent.click(sheet.getByRole("radio", { name: "Eu trouxe" }));
    await userEvent.click(sheet.getByRole("button", { name: "Buscar cliente cadastrado" }));
    expect(sheet.queryByRole("radio", { name: "Eu trouxe" })).not.toBeInTheDocument();
    await startRegistering();
    expect(sheet.getByRole("radio", { name: "Eu trouxe" })).not.toBeChecked();
    await fill(sheet.getByLabelText("Nome"), " Nova");
    await fill(sheet.getByLabelText("WhatsApp"), "62999990001");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText("Diga quem trouxe este cliente.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "A imobiliária entregou" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Comprar" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(3));
    expect(bodies[2]).toMatchObject({ name: "Dora Nova", ownership: "agency" });
  });

  it("keeps the person typed in a new deal after a look at the search", async () => {
    server.use(
      http.get("*/api/contacts", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 7 } })),
    );
    open("?novo=1");
    const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    await userEvent.click(await sheet.findByRole("button", { name: "Cadastrar novo cliente" }));
    await fill(sheet.getByLabelText("Nome"), "Maria Souza");
    await fill(sheet.getByLabelText("WhatsApp"), "11912345678");
    const { value } = sheet.getByLabelText<HTMLInputElement>("WhatsApp");
    await userEvent.click(sheet.getByRole("button", { name: "Buscar cliente cadastrado" }));
    await userEvent.click(await sheet.findByRole("button", { name: "Cadastrar novo cliente" }));
    expect(sheet.getByLabelText("Nome")).toHaveValue("Maria Souza");
    expect(value).not.toBe("");
    expect(sheet.getByLabelText("WhatsApp")).toHaveValue(value);
    // A name typed in the search is newer, so it still comes along.
    await userEvent.click(sheet.getByRole("button", { name: "Buscar cliente cadastrado" }));
    await userEvent.type(await sheet.findByRole("searchbox"), "Maria Lima");
    await userEvent.click(sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
    expect(sheet.getByLabelText("Nome")).toHaveValue("Maria Lima");
    expect(sheet.getByLabelText("WhatsApp")).toHaveValue(value);
  });

  it("uses the record of someone already registered, and says when the filters hide the card", async () => {
    let body: unknown;
    server.use(
      http.post("*/api/contacts/matches", () =>
        HttpResponse.json({ data: [{ id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", reasons: ["whatsapp"] }] }),
      ),
      http.post("*/api/deals", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "novo" } }, { status: 201 });
      }),
    );
    open("?imovel=casa");
    await userEvent.click(within(await stageRegion("Novo")).getByRole("button", { name: /Adicionar negócio/ }));
    await fill(screen.getByLabelText("Nome"), "Beatriz");
    await fill(screen.getByLabelText("WhatsApp"), "62999990000");
    await userEvent.keyboard("{Enter}");
    await userEvent.click(await screen.findByRole("button", { name: /Usar este cadastro/ }));
    expect(await screen.findByText("Negócio criado. Os filtros atuais escondem este cartão.")).toBeInTheDocument();
    expect(body).toEqual({ contact_id: "bia", stage_id: "novo", intent: "buy", action_id: expect.any(String) });
  });

  it("registers the whole deal from the header, with the customer of the address", async () => {
    const id = "0193e0a0-0000-7000-8000-0000000000b1";
    let body: unknown;
    server.use(
      http.get("*/api/contacts/:id", () => HttpResponse.json({ data: { id, name: "Bia Inventada" } })),
      http.post("*/api/deals", async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ data: { id: "n", version: 1, stage_id: "novo" } }, { status: 201 });
      }),
    );
    open(`?novo=1&cliente=${id}`);
    const sheet = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    expect(await sheet.findByText("Bia Inventada")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Vender" }));
    await userEvent.type(sheet.getByLabelText("Valor em reais (opcional)"), "350.000");
    holdLeavingSheets();
    const save = sheet.getByRole("button", { name: "Salvar" });
    await userEvent.click(save);
    expect(await screen.findByText("Negócio criado.")).toBeInTheDocument();
    // On its way out it takes no second press, which would create another deal.
    await waitFor(() => expect(save.closest("[inert]")).not.toBeNull());
    expect(save).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Abrir negócio" }));
    expect(push).toHaveBeenCalledWith("/negocios/n");
    expect(body).toEqual({ contact_id: id, intent: "sell", source: null, property_title: null, value_cents: 35000000, action_id: expect.any(String) });
  });

  describe("with nobody registered yet", () => {
    let answers: (() => Response)[];
    const saved = () => HttpResponse.json({ data: { id: "n", version: 1, stage_id: "novo" } }, { status: 201 });
    const lost = () => HttpResponse.json({ error: { code: "internal", message: "Erro", field: null } }, { status: 500 });

    async function start(matches: object[] = []) {
      push.mockReset();
      answers = [saved];
      server.use(
        http.post("*/api/contacts/matches", () => HttpResponse.json({ data: matches })),
        http.post("*/api/deals", () => (answers.length > 1 ? answers.shift()! : answers[0]!)()),
      );
      const { client } = open();
      client.setQueryData(["customers", "has-no-contacts"], true);
      await stageRegion("Novo");
      return newDeal();
    }
    async function newDeal() {
      await userEvent.click(screen.getAllByRole("button", { name: "Novo negócio" })[0]!);
      return within(await screen.findByRole("dialog", { name: "Novo negócio" }));
    }
    async function save(sheet: Awaited<ReturnType<typeof newDeal>>) {
      await fill(sheet.getByLabelText("Nome"), "Bia Inventada");
      await fill(sheet.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.click(sheet.getByRole("radio", { name: "Comprar" }));
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    }

    it("starts with neither buying nor selling, and asks which before saving", async () => {
      const sent = vi.fn();
      const sheet = await start();
      server.use(
        http.post("*/api/deals", async ({ request }) => {
          sent(await request.json());
          return saved();
        }),
      );
      const wants = sheet.getByRole("radiogroup", { name: "O cliente quer" });
      expect(within(wants).queryByRole("radio", { checked: true })).not.toBeInTheDocument();
      // Every field that is missing is said at once.
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(wants).toHaveAccessibleDescription("Escolha uma opção."));
      expect(sheet.getByText("Informe o nome.")).toBeInTheDocument();
      await fill(sheet.getByLabelText("Nome"), "Bia Inventada");
      await fill(sheet.getByLabelText("WhatsApp"), "62999990000");
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(wants.contains(document.activeElement)).toBe(true));
      expect(sent).not.toHaveBeenCalled();
      await userEvent.click(within(wants).getByRole("radio", { name: "Vender" }));
      expect(wants).toHaveAccessibleDescription("");
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(sent).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ intent: "sell" })));
    });

    it("closes without asking when nothing was typed", async () => {
      const sheet = await start();
      await userEvent.click(sheet.getByRole("button", { name: "Cancelar" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    });

    it("opens the first deal, and only the first", async () => {
      await save(await start());
      await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/negocios/n"));
      expect(await screen.findByText("Negócio criado.")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Abrir negócio" })).not.toBeInTheDocument();
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

      const next = await newDeal();
      expect(next.getByRole("searchbox")).toBeInTheDocument();
      await userEvent.click(next.getByRole("button", { name: "Cadastrar novo cliente" }));
      await save(next);
      expect(await screen.findByRole("button", { name: "Abrir negócio" })).toBeInTheDocument();
      expect(push).toHaveBeenCalledOnce();
    });

    it("stays on the board after a lost answer", async () => {
      const sheet = await start();
      answers = [lost, saved];
      await save(sheet);
      await sheet.findByText(/^Não deu para confirmar se o negócio foi criado\./);
      await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
      expect(await screen.findByRole("button", { name: "Abrir negócio" })).toBeInTheDocument();
      expect(push).not.toHaveBeenCalled();
    });

    it("stays on the board when the person was already registered", async () => {
      const sheet = await start([{ id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", reasons: ["whatsapp"] }]);
      await save(sheet);
      await userEvent.click(await sheet.findByRole("button", { name: /Usar este cadastro/ }));
      expect(await screen.findByRole("button", { name: "Abrir negócio" })).toBeInTheDocument();
      expect(push).not.toHaveBeenCalled();
    });
  });

  it("keeps the filters in the address and never a document", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("", { onUrlUpdate });
    await stageRegion("Novo");
    await fill(screen.getByLabelText("Buscar por cliente"), "529.982.247-25");
    expect(await screen.findByText(/CPF e CNPJ não entram nesta busca/)).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(onUrlUpdate).not.toHaveBeenCalled();
    await userEvent.selectOptions(screen.getByLabelText("Responsável"), "Eu");
    await userEvent.selectOptions(screen.getByLabelText("Origem"), "Não informada");
    await waitFor(() => expect(asked.at(-1)).toBe("?assignee=me&source=none"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?responsavel=eu&origem=nao-informada");
    expect(await screen.findByText("5 negócios encontrados.")).toBeInTheDocument();
    expect(screen.getByText(/a posição considera só os cartões visíveis/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Lista" })).toHaveAttribute("href", expect.stringContaining("responsavel=eu"));
  });

  describe("on the phone, with one stage in view", () => {
    let left: number;
    const stageInView = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Etapa" }).selectedOptions[0]!.text;
    const area = () => document.querySelector("[data-stage]")!.parentElement!;
    const goTo = (index: number) => {
      left = index * 300;
      act(() => void area().dispatchEvent(new Event("scroll")));
    };
    const search = async (text: string) => {
      const field = screen.getByLabelText("Buscar por cliente");
      await userEvent.clear(field);
      if (text) await fill(field, text);
      await waitFor(() => expect(asked.at(-1)).toBe(text && `?customer=${text}`));
      await waitFor(() => expect(area()).toHaveAttribute("aria-busy", "false"));
      return field;
    };

    beforeEach(() => {
      left = 0;
      const media = vi.spyOn(window, "matchMedia").mockImplementation(
        () => Object.assign(new EventTarget(), { matches: false }) as unknown as MediaQueryList,
      );
      const box = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
        const index = this.matches("[data-stage]") ? [...this.parentElement!.children].indexOf(this) : -1;
        return index < 0 ? new DOMRect(0, 0, 320, 600) : new DOMRect(index * 300 - left, 0, 290, 600);
      });
      Element.prototype.scrollBy = ((to: ScrollToOptions) => goTo((left + to.left!) / 300)) as typeof Element.prototype.scrollBy;
      const found: Record<string, string> = { Dora: "visita", Elis: "fechado", Zeca: "" };
      server.use(
        http.get("*/api/deals/board", ({ request }) => {
          const { search, searchParams } = new URL(request.url);
          asked.push(search);
          const customer = searchParams.get("customer");
          const shown = columns.map((item) =>
            customer === null || customer === "Cliente" || found[customer] === item.stage.id ? item : { ...item, deals: [], total: 0 },
          );
          return HttpResponse.json({ data: shown });
        }),
      );
      return () => {
        media.mockRestore();
        box.mockRestore();
      };
    });

    it("goes to the first stage with a result, says it, and goes back without the search", async () => {
      open();
      await stageRegion("Novo");
      expect(stageInView()).toBe("Novo (3)");
      const field = await search("Dora");
      await waitFor(() => expect(stageInView()).toBe("Visita (1)"));
      expect(screen.getByText("Mostrando a etapa Visita.").parentElement).toHaveAttribute("role", "status");
      expect(field).toHaveFocus();
      await search("Elis");
      await waitFor(() => expect(stageInView()).toBe("Fechado (1)"));
      await search("Zeca");
      expect(stageInView()).toBe("Fechado (0)");
      await search("");
      await waitFor(() => expect(stageInView()).toBe("Novo (3)"));
      expect(screen.getByText("Mostrando a etapa Novo.")).toBeInTheDocument();
    });

    it("stays where there is a result, and where the person went meanwhile", async () => {
      open();
      await stageRegion("Novo");
      goTo(1);
      await search("Cliente");
      expect(stageInView()).toBe("Visita (1)");
      await search("Elis");
      await waitFor(() => expect(stageInView()).toBe("Fechado (1)"));
      goTo(3);
      await search("");
      expect(stageInView()).toBe("Perdido (0)");
    });

    it("moves nobody without a filter, or when a card leaves the stage in view", async () => {
      open();
      await stageRegion("Novo");
      goTo(3);
      await search("Dora");
      await waitFor(() => expect(stageInView()).toBe("Visita (1)"));
      await search("");
      await waitFor(() => expect(stageInView()).toBe("Perdido (0)"));
      columns = columns.map((item) => (item.stage.id === "visita" ? { ...item, deals: [], total: 0 } : item));
      goTo(1);
      act(() => void window.dispatchEvent(new Event("visibilitychange")));
      await waitFor(() => expect(stageInView()).toBe("Visita (0)"));
    });
  });

  it("never says that a filter is off while its options load, or when they fail", async () => {
    const { held, release } = heldRequest();
    let failing = false;
    server.use(
      http.get("*/api/labels", async () => {
        await held;
        return failing
          ? error({ status: 404, code: "not_found", message: "x" })
          : HttpResponse.json({ data: [{ id: labelId, name: "Urgente", color: "red", contacts: 0, deals: 1 }] });
      }),
    );
    const { unmount } = open(`?etiqueta=${labelId}`);
    const label = () => screen.getByRole("combobox", { name: "Etiqueta" });
    await waitFor(() => expect(label()).toHaveDisplayValue("Carregando…"));
    release();
    await waitFor(() => expect(label()).toHaveDisplayValue("Urgente"));
    unmount();
    failing = true;
    open(`?etiqueta=${labelId}`);
    await waitFor(() => expect(label()).toHaveDisplayValue("Não carregado"));
    await userEvent.selectOptions(label(), "Todas");
    expect(label()).toHaveDisplayValue("Todas");
  });

  it("loads 30 more, keeps them after a refresh and puts the focus on the first new card", async () => {
    columns[0] = column("novo", "new", Array.from({ length: 65 }, (_, index) => deal(`${index}`, "novo")), "Novo");
    open();
    const region = await stageRegion("Novo");
    expect(within(region).getByText("Mostrando 30 de 65")).toBeInTheDocument();
    await userEvent.click(within(region).getByRole("button", { name: "Carregar mais" }));
    expect(await within(region).findByText("Mostrando 60 de 65")).toBeInTheDocument();
    await waitFor(() => expect(region.querySelector('[data-deal="30"]')).toHaveFocus());
    await userEvent.click(button("Mover negócio de Cliente 40"));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(asked.filter((query) => query.includes("page=2"))).toHaveLength(2));
    expect(within(region).getByText("Mostrando 60 de 65")).toBeInTheDocument();
    await userEvent.click(within(region).getByRole("button", { name: "Carregar mais" }));
    await waitFor(() => expect(region.querySelector('[data-deal="60"]')).toHaveFocus());
    expect(within(region).queryByText(/^Mostrando/)).not.toBeInTheDocument();
  });

  it("says when a column fails to load more, leaves the focus alone and loads on the next try", async () => {
    columns[0] = column("novo", "new", Array.from({ length: 40 }, (_, index) => deal(`${index}`, "novo")), "Novo");
    open();
    const region = await stageRegion("Novo");
    server.use(http.get("*/api/deals", () => error({ status: 422, code: "x", message: "x" }), { once: true }));
    await userEvent.click(within(region).getByRole("button", { name: "Carregar mais" }));
    expect(await within(region).findByText("Não foi possível carregar mais.")).toBeInTheDocument();
    expect(within(region).getByText("Mostrando 30 de 40")).toBeInTheDocument();
    expect(region.querySelector('[data-deal]:focus')).toBeNull();
    await userEvent.click(within(region).getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(region.querySelector('[data-deal="30"]')).toHaveFocus());
    expect(within(region).queryByText("Não foi possível carregar mais.")).not.toBeInTheDocument();
  });

  it("sends the focus to the heading when the focused card leaves the board", async () => {
    open();
    await stageRegion("Novo");
    button("Mover negócio de Cliente a").focus();
    columns = [{ ...columns[0]!, total: 2, deals: columns[0]!.deals.slice(1) }, ...columns.slice(1)];
    window.dispatchEvent(new Event("visibilitychange"));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Novo" })).toHaveFocus());
    expect(findSpot(columns, "a")).toBeUndefined();
  });

  it("lists with order and stage, and shows its empty and failed states", async () => {
    const { unmount } = open("?ver=lista&ordem=maior-valor&pagina=1");
    const table = await screen.findByRole("table", { name: "Negócios, página 1 de 1" });
    expect(within(table).getAllByRole("row")).toHaveLength(6);
    expect(asked.at(-1)).toBe("?sort=highest_value&page=1&per_page=20");
    unmount();
    columns = columns.map((item) => ({ ...item, deals: [], total: 0 }));
    const empty = open("?ver=lista");
    expect(await screen.findByText("Nenhum negócio ainda")).toBeInTheDocument();
    empty.unmount();
    server.use(http.get("*/api/deals/board", () => error({ status: 422, code: "x", message: "x" })));
    open();
    expect(await screen.findByText("Não foi possível carregar seus negócios.")).toBeInTheDocument();
  });

  it("lists who is responsible only when some deal is not only of who reads", async () => {
    const ana = { id: "pessoa-ana", name: "Ana Exemplo" };
    columns = [column("novo", "new", [deal("a", "novo", { assignees: [ana] }), deal("b", "novo", { assignees: [ana] })], "Novo")];
    const alone = open("?ver=lista");
    const heads = async () => within(await screen.findByRole("table")).getAllByRole("columnheader").map(({ textContent }) => textContent);
    expect(await heads()).toEqual(["Cliente", "Imóvel", "Etapa", "Valor", "Próxima ação", "Prazo", "Última mudança", "Ações"]);
    alone.unmount();
    for (const assignees of [[], [{ id: "caio", name: "Caio Teste" }], [ana, { id: "caio", name: "Caio Teste" }]]) {
      columns[0]!.deals[1] = deal("b", "novo", { assignees });
      const { unmount } = open("?ver=lista");
      expect(await heads()).toContain("Responsáveis");
      unmount();
    }
  });

  it.each([
    ["who may close", ["customer:read", "customer:write", "deal:close"], true],
    ["nobody else", ["customer:read", "customer:write"], false],
  ])("says in an empty Fechado what closing asks for, to %s", async (_, permissions, says) => {
    const text = "Para fechar um negócio, você vai precisar do CPF ou CNPJ, do RG e do endereço de quem compra.";
    const withCard = open();
    expect(within(await stageRegion("Fechado")).queryByText(text)).not.toBeInTheDocument();
    withCard.unmount();
    columns = columns.map((item) => ({ ...item, deals: [], total: 0 }));
    open("", { permissions });
    expect(await within(await stageRegion("Fechado")).findByText("Nenhum negócio nesta etapa.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryAllByText(text)).toHaveLength(says ? 1 : 0));
  });

  it("invites to the first deal, and says when the filters find nothing", async () => {
    columns = columns.map((item) => ({ ...item, deals: [], total: 0 }));
    const first = open();
    expect(within(await stageRegion("Novo")).getByText("Nenhum negócio ainda")).toBeInTheDocument();
    expect(within(await stageRegion("Visita")).getByText("Nenhum negócio nesta etapa.")).toBeInTheDocument();
    first.unmount();
    open(`?etiqueta=${labelId}`);
    await userEvent.click(await screen.findByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(screen.queryByText("Nada encontrado com estes filtros")).not.toBeInTheDocument());
  });
});
