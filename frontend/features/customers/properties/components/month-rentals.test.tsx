import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { MonthRental, MonthSums } from "../schemas/month";
import { DueMonthPicker, emptyText, MonthRentalList, MonthSumsList, RentalFilters } from "./month-rentals";
import { january } from "./month-test-support";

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

function Sums(props: { sums: MonthSums; hasToCheck: boolean }) {
  const [showsOthers, setShowsOthers] = useState(false);
  return <MonthSumsList {...props} showsOthers={showsOthers} onToggleOthers={() => setShowsOthers(!showsOthers)} />;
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
  const sums: MonthSums = { toReceive: 0, late: 250_000, ofOwners: null, feeToReceive: null, advanced: 0, paidInExcess: 142_857 };
  renderSignedIn(<Sums sums={sums} hasToCheck={false} />);
  expect(screen.getAllByRole("term").map(({ textContent }) => textContent)).toEqual([
    "A receber",
    "Em atraso",
    "Pago a mais por inquilinos",
  ]);
  expect(screen.queryByText(/meses a conferir/)).not.toBeInTheDocument();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("keeps the money out of its place on sight, with the others behind one line that says them", async () => {
  const sums: MonthSums = { toReceive: 700_000, late: 10_000, ofOwners: 225_000, feeToReceive: 0, advanced: 90_000, paidInExcess: 5_000 };
  renderSignedIn(<Sums sums={sums} hasToCheck={false} />);
  const shown = () => screen.getAllByRole("term").map(({ textContent }) => textContent);
  const main = ["A receber", "Em atraso", "Adiantado por você", "Pago a mais por inquilinos"];
  expect(shown()).toEqual(main);
  const others = screen.getByRole("button", { name: /^Dinheiro dos proprietários e sua taxa/ });
  // Without the fee, which is zero.
  expect(others).toHaveTextContent(/^Dinheiro dos proprietários e sua taxa De proprietários com você: R\$ 2\.250,00$/);
  await userEvent.click(others);
  expect(shown()).toEqual([...main, "De proprietários com você", "Taxa a receber"]);
  expect(others).toHaveTextContent(/^Dinheiro dos proprietários e sua taxa$/);
});

it("shows the fee beside what is late, never added, and says what a month to check counts", () => {
  const sums: MonthSums = { toReceive: 0, late: 10_714, ofOwners: null, feeToReceive: 25_000, advanced: 0, paidInExcess: 0 };
  renderSignedIn(<Sums sums={sums} hasToCheck />);
  const of = (name: string) => screen.getByText(name, { selector: "dt" }).parentElement;
  expect(of("Em atraso")).toHaveTextContent("Em atrasoR$ 107,14De todos os meses.");
  expect(of("A receber")).toHaveTextContent("A receberR$ 0,00Neste mês.");
  expect(
    screen.getByText(/^Do que o inquilino paga direto ao proprietário, conta só a sua taxa\. Dos meses a conferir, só o que falta pelo contrato\.$/),
  ).toBeVisible();
  expect(screen.getByRole("button")).toHaveTextContent("Sua taxa Taxa a receber: R$ 250,00 (pode já estar em Em atraso)");
  expect(of("Taxa a receber")).toHaveTextContent(/^Taxa a receberR\$ 250,00.*não some os dois\.$/);
});

it("names only the money of the owners when no fee is paid apart", () => {
  const sums: MonthSums = { toReceive: 0, late: 0, ofOwners: 225_000, feeToReceive: null, advanced: 0, paidInExcess: 0 };
  renderSignedIn(<Sums sums={sums} hasToCheck={false} />);
  expect(screen.getByRole("button")).toHaveTextContent(/^Dinheiro dos proprietários De proprietários com você: R\$ 2\.250,00$/);
});

it("filters by what is late or to transfer, of every month", async () => {
  const onChange = vi.fn();
  renderSignedIn(<RentalFilters value="all" counts={{ late: 2, toTransfer: 3, feeToReceive: 1, toCheck: 4 }} onChange={onChange} />);
  const late = screen.getByRole("radio", { name: /^Em atraso \(2\)/ });
  expect(screen.getByRole("radiogroup", { name: "Mostrar" })).toHaveAccessibleDescription(
    "“Todos” é só do mês escolhido. As outras opções são de todos os meses.",
  );
  await userEvent.click(late);
  expect(onChange).toHaveBeenCalledExactlyOnceWith("late");
  for (const name of [/^A repassar \(3\)/, /^Taxa a receber \(1\)/, /^A conferir \(4\)/]) {
    expect(screen.getByRole("radio", { name })).toBeInTheDocument();
  }
  expect(emptyText("feeToReceive", "2027-03")).toBe("Nenhuma taxa a receber agora.");
  expect(emptyText("toCheck", "2027-03")).toBe("Nenhum mês a conferir.");
  expect(emptyText("all", "2027-03")).toBe("Nenhum aluguel vence em março de 2027.");
});

it("opens the month in the property", () => {
  renderSignedIn(<MonthRentalList rentals={[rental()]} />);
  const link = screen.getByRole("link");
  expect(link).toHaveAttribute("href", "/imoveis/IM-0042?locacao=locacao&mes=2027-01");
  expect(link).toHaveTextContent("Há 12 dias. Faltam R$ 2.500,00");
});

it("filters without the numbers while they load", () => {
  renderSignedIn(<RentalFilters value="late" counts={undefined} onChange={() => {}} />);
  expect(screen.getByRole("radio", { name: /^Em atraso(?! \()/ })).toBeChecked();
});
