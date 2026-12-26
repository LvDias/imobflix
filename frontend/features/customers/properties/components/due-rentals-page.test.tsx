import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { DueRentalsPage } from "./due-rentals-page";
import { MonthNoticesBlock } from "./month-notices";

type Schemas = components["schemas"];

const row: Schemas["AccountRentalMonthDto"] = {
  property_id: "imovel",
  rental_id: "locacao",
  code: "IM-0042",
  title: "Apartamento Exemplo",
  month: {
    month: "2027-01",
    version: 0,
    situation: "late",
    rent_receiver: "broker",
    total_cents: 250_000,
    due_on: "2027-02-10",
    days_late: 12,
    missing_cents: 250_000,
    late_cents: 250_000,
    excess_cents: 0,
    to_transfer_cents: 0,
    transfer_on: null,
    advanced_cents: 0,
    fee_to_receive_cents: 0,
    is_to_check: false,
  },
};
const toTransfer = (transfer_on: string) => ({
  ...row,
  month: { ...row.month, situation: "paid" as const, missing_cents: 0, late_cents: 0, to_transfer_cents: 225_000, transfer_on },
});
const summary: Schemas["AccountRentalMonthSummaryDto"] = {
  due_month: "2027-02",
  last_due_month: "2027-03",
  to_receive_cents: 700_000,
  late_cents: 250_000,
  to_transfer_cents: 225_000,
  advanced_cents: 0,
  excess_cents: 0,
  fee_to_receive_cents: 25_000,
  counts: { all: 8, late: 2, to_transfer: 3, fee_to_receive: 1, to_check: 4 },
};
const documents = ["customer:read", "customer:document", "property:read"];

let rows: Schemas["AccountRentalMonthDto"][];
let total: number;
let asked: Record<string, string>[];

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
  rows = [row];
  total = 1;
  asked = [];
  const answer = ({ request }: { request: Request }) => {
    asked.push(Object.fromEntries(new URL(request.url).searchParams));
    return HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total } });
  };
  server.use(
    http.get("*/api/properties/rental-months", answer),
    http.get("*/api/properties/rental-months/summary", ({ request }) => {
      const due_month = new URL(request.url).searchParams.get("due_month")!;
      const isCurrent = due_month === "2027-02";
      return HttpResponse.json({ data: { ...summary, due_month, to_receive_cents: isCurrent ? 700_000 : 100_000 } });
    }),
    http.get("*/api/properties/rental-month-notices", answer),
  );
});
afterEach(() => {
  vi.useRealTimers();
});

const open = (searchParams = "") =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <DueRentalsPage areas={null} />
    </NuqsTestingAdapter>,
    documents,
    "individual",
    true,
    false,
    true,
  );

describe("the rents of a month", () => {
  it("shows the ones due this month, with the sums, and then the ones of the next", async () => {
    open();
    expect(await screen.findByRole("link", { name: /^Apartamento Exemplo IM-0042 Janeiro de 2027/ })).toBeInTheDocument();
    expect(await screen.findByText("R$ 7.000,00")).toBeInTheDocument();
    expect(asked).toEqual([{ due_month: "2027-02", filter: "all", page: "1", per_page: "20" }]);
    await userEvent.click(screen.getByRole("button", { name: "Próximo mês" }));
    expect(screen.queryByText("R$ 7.000,00")).not.toBeInTheDocument();
    expect(await screen.findByText("R$ 1.000,00")).toBeInTheDocument();
    expect(asked[1]).toMatchObject({ due_month: "2027-03" });
    expect(screen.getByRole("button", { name: "Próximo mês" })).toHaveAttribute("aria-disabled", "true");
  });

  it("keeps the other amounts open when the month changes", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Dinheiro dos proprietários e sua taxa/ }));
    await userEvent.click(screen.getByRole("button", { name: "Próximo mês" }));
    expect(await screen.findByText("R$ 1.000,00")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Dinheiro dos proprietários e sua taxa/ })).toHaveAttribute("aria-expanded", "true");
  });

  it("opens with the filter of the address, and takes a month that is not one as the current", async () => {
    open("?mostrar=repassar&mes=2027-13");
    await waitFor(() => expect(asked[0]).toMatchObject({ due_month: "2027-02", filter: "to_transfer" }));
    expect(await screen.findByRole("radio", { name: /^A repassar \(3\)/ })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: /^Em atraso \(2\)/ }));
    await waitFor(() => expect(asked.at(-1)).toMatchObject({ filter: "late", page: "1" }));
  });

  it.each([
    ["taxa", "fee_to_receive", /^Taxa a receber \(1\)/],
    ["conferir", "to_check", /^A conferir \(4\)/],
  ])("opens %s of the address, of every month", async (shown, filter, name) => {
    open(`?mostrar=${shown}`);
    await waitFor(() => expect(asked[0]).toMatchObject({ filter }));
    expect(await screen.findByRole("radio", { name })).toBeChecked();
    expect(screen.getByRole("button", { name: /^Dinheiro dos proprietários e sua taxa/ })).toHaveTextContent(
      "De proprietários com você: R$ 2.250,00 · Taxa a receber: R$ 250,00 (pode já estar em Em atraso)",
    );
  });

  it("says how to turn the control on when nothing is due", async () => {
    rows = [];
    total = 0;
    open();
    expect(await screen.findByText("Nenhum aluguel vence em fevereiro de 2027.")).toBeInTheDocument();
    // Also for who has no rental yet, or said that nobody manages it.
    expect(screen.getByText(/^Abra o imóvel alugado e, na locação, toque em Controlar o mês a mês\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/imoveis?situacao=todas");
  });

  it("says that it failed, without the sums, and tries again", async () => {
    let fails = true;
    server.use(
      http.get("*/api/properties/rental-months", () =>
        fails
          ? new HttpResponse(null, { status: 400 })
          : HttpResponse.json({ data: rows, meta: { page: 1, per_page: 20, total } }),
      ),
    );
    open();
    expect(await screen.findByText("Não foi possível carregar os aluguéis.")).toBeInTheDocument();
    expect(screen.queryByText("A receber")).not.toBeInTheDocument();
    fails = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("link", { name: /^Apartamento Exemplo/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Lista de aluguéis" })).toHaveFocus();
  });
});

describe("on Início", () => {
  const show = (kind: "late" | "transfer", permissions = documents, isOn = true) =>
    renderSignedIn(<MonthNoticesBlock kind={kind} />, permissions, "individual", true, false, isOn);

  it.each([
    ["late", "Aluguéis em atraso (7)", row, "Janeiro de 2027 · venceu em 10/02/2027, há 12 dias"],
    ["transfer", "Repasses para fazer (7)", toTransfer("2027-02-15"), "Janeiro de 2027 · desde 15/02/2027"],
    ["transfer", "Repasses para fazer (7)", toTransfer("2027-02-22"), "Janeiro de 2027 · para hoje"],
  ] as const)("tells it without an amount: %s, %s", async (kind, title, notice, text) => {
    rows = [notice];
    total = 7;
    show(kind);
    const block = await screen.findByRole("region", { name: title });
    expect(within(block).getByRole("listitem")).toHaveTextContent(`${notice.code} · ${text}`);
    expect(within(block).getByRole("link", { name: /^Ver .* \(mais 6\)$/ })).toBeInTheDocument();
    expect(block).not.toHaveTextContent("R$");
    expect(asked).toEqual([{ kind, per_page: "5" }]);
  });

  it("shows nothing without something to say", async () => {
    rows = [];
    total = 0;
    const { container } = show("late");
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(container).toBeEmptyDOMElement();
  });

  it.each([
    ["the control off", documents, false],
    ["no access to documents", ["customer:read", "property:read"], true],
  ])("asks nothing with %s", (_, permissions, isOn) => {
    const { client, container } = show("late", permissions, isOn);
    expect(client.isFetching()).toBe(0);
    expect(container).toBeEmptyDOMElement();
  });
});
