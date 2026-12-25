import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { MonthRental, MonthSums } from "../schemas/month";
import { DueMonthPicker, emptyText, MonthNoticesBlock, MonthRentalList, MonthSumsList, RentalFilters } from "./month-rentals";
import { january, paid } from "./month-test-support";

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2027-02-22T15:00:00Z"), toFake: ["Date"] });
});
afterEach(() => {
  vi.useRealTimers();
});

const rental = (month = january({ situation: "late", daysLate: 12 }), code = "IM-0042"): MonthRental => ({
  propertyId: code,
  title: "Apartamento Exemplo",
  code,
  month,
});

function Picker() {
  const [month, setMonth] = useState("2027-02");
  return <DueMonthPicker month={month} last="2027-03" count={8} onChange={setMonth} />;
}

it("goes up to the last month that the API answers, and keeps the focus there", async () => {
  renderSignedIn(<Picker />);
  const next = screen.getByRole("button", { name: "Próximo mês" });
  expect(screen.queryByRole("button", { name: "Voltar para este mês" })).not.toBeInTheDocument();
  await userEvent.click(next);
  expect(screen.getByText("Vencem em março de 2027")).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("Março de 2027, 8 aluguéis");
  expect(next).toHaveAttribute("aria-disabled", "true");
  expect(next).toHaveFocus();
  await userEvent.click(next);
  expect(screen.getByText("Vencem em março de 2027")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Voltar para este mês" }));
  expect(screen.getByText("Vencem em fevereiro de 2027")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Mês anterior" })).toHaveFocus();
});

it("shows only the sums that there are", () => {
  const sums: MonthSums = { toReceive: 0, late: 250_000, ofOwners: null, advanced: 0, paidInExcess: 142_857 };
  renderSignedIn(<MonthSumsList sums={sums} />);
  expect(screen.getAllByRole("term").map(({ textContent }) => textContent)).toEqual([
    "A receber",
    "Em atraso",
    "Pago a mais por inquilinos",
  ]);
});

it("filters by what is late or to transfer, of every month", async () => {
  const onChange = vi.fn();
  renderSignedIn(<RentalFilters value="all" counts={{ late: 2, toTransfer: 3 }} onChange={onChange} />);
  const late = screen.getByRole("radio", { name: /^Em atraso \(2\)/ });
  expect(late).toHaveAccessibleDescription("De todos os meses");
  await userEvent.click(late);
  expect(onChange).toHaveBeenCalledExactlyOnceWith("late");
  expect(emptyText("all", "2027-03")).toBe("Nenhum aluguel vence em março de 2027.");
});

it("opens the month in the property", () => {
  renderSignedIn(<MonthRentalList rentals={[rental()]} />);
  const link = screen.getByRole("link");
  expect(link).toHaveAttribute("href", "/imoveis/IM-0042?locacao=locacao&mes=2027-01");
  expect(link).toHaveTextContent("Há 12 dias. Faltam R$ 2.500,00");
});

it.each([
  ["late", "Aluguéis em atraso (7)", rental(), "Janeiro de 2027 · venceu em 10/02/2027, há 12 dias"],
  ["transfer", "Repasses para fazer (7)", rental(paid()), "Janeiro de 2027 · desde 15/02/2027"],
  ["transfer", "Repasses para fazer (7)", rental(paid({ transferOn: "2027-02-22" })), "Janeiro de 2027 · para hoje"],
] as const)("tells on Início, without an amount: %s, %s", (kind, title, row, text) => {
  renderSignedIn(
    <MonthNoticesBlock kind={kind} query={{ data: { rows: [row], total: 7 }, isLoadingError: false, refetch: () => {} }} />,
  );
  const block = screen.getByRole("region", { name: title });
  expect(within(block).getByText(text)).toBeInTheDocument();
  expect(block).not.toHaveTextContent("R$");
});

it.each([
  ["nothing to say", { data: { rows: [], total: 0 }, isLoadingError: false }],
  ["a failure", { isLoadingError: true }],
])("shows nothing on Início with %s", (_, query) => {
  const { container } = renderSignedIn(<MonthNoticesBlock kind="late" query={{ ...query, refetch: () => {} }} />);
  expect(container).toBeEmptyDOMElement();
});
