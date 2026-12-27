import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { AgendaPage } from "./agenda-page";
import { ana, birthday, caio, followUp, pageOf, serveFollowUps } from "./test-support";

let rows: components["schemas"]["FollowUpDto"][];
let asked: URLSearchParams[];
let askedBirthdays: URLSearchParams[];

function open(searchParams = "", { isWide = true, onUrlUpdate }: { isWide?: boolean; onUrlUpdate?: OnUrlUpdateFunction } = {}) {
  vi.spyOn(window, "matchMedia").mockImplementation(
    () => Object.assign(new EventTarget(), { matches: isWide }) as unknown as MediaQueryList,
  );
  return renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <AgendaPage />
      <Toaster />
    </NuqsTestingAdapter>,
    ["customer:read", "customer:write", "customer:manage"],
  );
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const title = (name: string) => screen.findByRole("heading", { level: 2, name });
const today = "terça-feira, 22 de dezembro de 2026";

describe("the calendar of the Agenda", () => {
  beforeEach(() => {
    // 12:00 of a Tuesday in São Paulo.
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    serveMembers([member(caio, "Caio Teste"), member(ana, "Ana Exemplo", true)]);
    rows = [];
    askedBirthdays = [];
    asked = serveFollowUps(() => rows);
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) => {
        const query = new URL(request.url).searchParams;
        askedBirthdays.push(query);
        const isIn = ({ birthday_on }: { birthday_on: string }) =>
          birthday_on >= query.get("from")! && birthday_on <= query.get("to")!;
        return pageOf(request, [birthday("bia", 1)].filter(isIn));
      }),
    );
    return () => {
      vi.useRealTimers();
      vi.restoreAllMocks();
    };
  });

  it("opens in the week of today, and reads only its days", async () => {
    rows = [
      followUp("tarde", 0, { due_time: "14:30" }),
      followUp("cedo", 0, { due_time: "10:00" }),
      followUp("ontem", -1),
      followUp("feito", -1, { due_time: "09:00", is_completed: true, deal: { id: "negocio" } }),
      followUp("visita", 2, { action: "Visita: Casa", due_time: "16:00", visit: {}, assignee: { id: caio, name: "Caio Teste" } }),
    ];
    open("?responsavel=todos");
    await title("20 a 26 de dezembro de 2026");
    expect(await screen.findByRole("button", { name: `14:30, Follow-up: Ação tarde, Bia Inventada, ${today}` })).toBeInTheDocument();
    expect(button(`10:00, Passou da hora, Follow-up: Ação cedo, Bia Inventada, ${today}`)).toHaveTextContent("10:00 · Passou da hora");
    expect(button(/^Atrasado, Follow-up: Ação ontem/)).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /^16:00, Visita: Casa, Bia Inventada, Responsável: Caio Teste, quinta-feira/ })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^09:00, Concluído, Follow-up: Ação feito/ })).toHaveAttribute("href", "/negocios/negocio");
    expect(await screen.findByRole("link", { name: /^Aniversário: Cliente bia, quarta-feira/ })).toHaveAttribute("href", "/clientes/bia");
    expect(screen.getByRole("link", { name: "Calendário" })).toHaveAttribute("aria-current", "page");
    expect(asked.some((query) => query.has("when"))).toBe(false);
    for (const query of [asked.find((one) => one.has("from")), askedBirthdays[0]]) {
      expect([query?.get("from"), query?.get("to")]).toEqual(["2026-12-20", "2026-12-26"]);
    }
  });

  it("opens today when the address has a date that no calendar reaches", async () => {
    open("?visao=mes&data=9999-12-31");
    await title("dezembro de 2026");
  });

  it("does not say that a day is empty before it knows", async () => {
    server.use(http.get("*/api/contacts/birthdays", () => HttpResponse.json({}, { status: 400 })));
    open("?visao=mes", { isWide: false });
    await screen.findByText("Não foi possível carregar sua agenda.");
    expect(screen.queryByText("Nenhum compromisso neste dia.")).not.toBeInTheDocument();
    expect(button(today)).toBeInTheDocument();
  });

  it("moves, says the new period and goes back to today, with the view in the address", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("", { onUrlUpdate });
    await title("20 a 26 de dezembro de 2026");
    await userEvent.click(button("Próxima semana"));
    await title("27 de dezembro de 2026 a 2 de janeiro de 2027");
    expect(await screen.findByText("27 de dezembro de 2026 a 2 de janeiro de 2027: nenhum compromisso.")).toHaveAttribute("role", "status");
    await userEvent.click(button("Mês"));
    await title("dezembro de 2026");
    expect(button("Mês")).toHaveAttribute("aria-pressed", "true");
    expect(onUrlUpdate).toHaveBeenLastCalledWith(expect.objectContaining({ queryString: "?data=2026-12-29&visao=mes" }));
    await userEvent.click(button("Próximo mês"));
    await title("janeiro de 2027");
    await userEvent.click(button("Hoje"));
    await title("dezembro de 2026");
  });

  it("opens what is pressed in the form that already exists", async () => {
    rows = [followUp("tarde", 0, { due_time: "14:30" })];
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^14:30/ }));
    const sheet = await screen.findByRole("dialog", { name: "Editar follow-up" });
    expect(within(sheet).getByLabelText("Horário (opcional)")).toHaveValue("14:30");
    expect(within(sheet).getByRole("button", { name: "Remover follow-up" })).toBeInTheDocument();
  });

  it("starts a new one in the hour that was pressed, or in the day by the button", async () => {
    const { container } = open();
    await title("20 a 26 de dezembro de 2026");
    const day = container.querySelector<HTMLElement>('[data-day="2026-12-24"]')!;
    // From 07:00 to 21:00.
    vi.spyOn(day, "getBoundingClientRect").mockReturnValue({ top: 100, height: 1400 } as DOMRect);
    fireEvent.click(day, { clientY: 100 + 350 });
    const sheet = within(await screen.findByRole("dialog", { name: "Novo follow-up" }));
    expect(sheet.getByLabelText("Data")).toHaveValue("2026-12-24");
    expect(sheet.getByLabelText("Horário (opcional)")).toHaveValue("10:00");
    await userEvent.click(sheet.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(button(`Novo follow-up em ${today}`));
    const second = within(await screen.findByRole("dialog", { name: "Novo follow-up" }));
    expect(second.getByLabelText("Data")).toHaveValue("2026-12-22");
    expect(second.getByLabelText("Horário (opcional)")).toHaveValue("");
  });

  it("has up to three in a day of the month, and the number opens the day with all of them", async () => {
    rows = ["a", "b", "c", "d"].map((id) => followUp(id, 0));
    open("?visao=mes");
    const more = await screen.findByRole("button", { name: `+2 em ${today}: ver o dia` });
    expect(screen.getAllByRole("button", { name: /^Follow-up: / })).toHaveLength(2);
    await userEvent.click(more);
    expect(await title(today)).toHaveFocus();
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^Follow-up: / })).toHaveLength(4));
  });

  it("opens in the day on a phone, and its month has the list of the chosen day", async () => {
    rows = [followUp("hoje", 0), followUp("feito", 0, { is_completed: true }), followUp("amanha", 1)];
    open("", { isWide: false });
    await title(today);
    await userEvent.click(button("Mês"));
    const chosen = await screen.findByRole("button", { name: `${today}, 2 compromissos` });
    expect(chosen).toHaveAttribute("aria-pressed", "true");
    expect(button("Concluir: Ação hoje")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Concluído, Follow-up: Ação feito/ })).toHaveAttribute("href", "/clientes/bia");
    const next = button("quarta-feira, 23 de dezembro de 2026, 2 compromissos");
    await userEvent.click(next);
    const list = await screen.findByRole("region", { name: "quarta-feira, 23 de dezembro de 2026" });
    expect(within(list).getByRole("link", { name: "Cliente bia" })).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: "Concluir: Ação amanha" })).toBeInTheDocument();
    expect(next).toHaveFocus();
  });

  it("says that it failed, keeps the days and tries again", async () => {
    let fails = true;
    rows = [followUp("hoje", 0)];
    server.use(
      http.get("*/api/follow-ups", ({ request }) =>
        fails && new URL(request.url).searchParams.has("from") ? HttpResponse.json({}, { status: 500 }) : undefined,
      ),
    );
    open();
    await screen.findByText("Não foi possível carregar sua agenda.");
    expect(button(`Novo follow-up em ${today}`)).toBeInTheDocument();
    fails = false;
    await userEvent.click(button("Tentar novamente"));
    expect(screen.getByRole("region", { name: "Calendário" })).toHaveFocus();
    expect(await screen.findByRole("button", { name: /^Follow-up: Ação hoje/ })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
