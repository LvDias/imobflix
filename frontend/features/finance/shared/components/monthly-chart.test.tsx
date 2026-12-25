import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MonthlyChart, type MonthRow } from "./monthly-chart";

const file = vi.hoisted(() => ({ isLost: false }));
vi.mock("./monthly-drawing", async (original) => {
  const drawing = await original<typeof import("./monthly-drawing")>();
  return {
    get MonthlyDrawing() {
      if (file.isLost) throw new Error("Failed to load chunk");
      return drawing.MonthlyDrawing;
    },
  };
});

const rows = (total: number): MonthRow<"income" | "expense">[] =>
  Array.from({ length: 12 }, (_, index) => ({
    month: index + 1,
    income: { total, settled: total / 2 },
    expense: { total: 0, settled: 0 },
  }));

function open(total: number) {
  render(
    <MonthlyChart
      form="bars"
      title="Receitas e gastos por mês"
      fact="A maior receita foi em março."
      year={2026}
      series={["income", "expense"]}
      rows={rows(total)}
    />,
  );
}

describe("MonthlyChart", () => {
  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 640, 260));
    file.isLost = false;
    return () => vi.restoreAllMocks();
  });

  it.each([
    [1280, "MarçoR$ 1.000,00R$ 500,00R$ 0,00R$ 0,00"],
    [360, "MarçoR$ 1.000,00Efetivado: R$ 500,00R$ 0,00Efetivado: R$ 0,00"],
  ])("has a name with the main fact and the same numbers in a table at %ipx", async (width, text) => {
    const media = Object.assign(new EventTarget(), { matches: width >= 768 }) as unknown as MediaQueryList;
    vi.spyOn(window, "matchMedia").mockReturnValue(media);
    open(100_000);
    expect(await screen.findByRole("img", { name: "A maior receita foi em março." })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver em tabela" }));
    const march = within(screen.getByRole("table", { name: "Receitas e gastos por mês" })).getByRole("row", { name: /Março/ });
    expect(march).toHaveTextContent(text);
    expect(screen.queryByRole("img")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver em gráfico" })).toHaveFocus();
  });

  it("keeps the numbers when the file of the chart does not come, and opens it on another try", async () => {
    file.isLost = true;
    open(100_000);
    const text = /^Não foi possível abrir o gráfico\. Os números estão em “Ver em tabela”\./;
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    await userEvent.click(screen.getByRole("button", { name: "Ver em tabela" }));
    expect(screen.getByRole("row", { name: /Março/ })).toHaveTextContent("R$ 1.000,00");
    await userEvent.click(screen.getByRole("button", { name: "Ver em gráfico" }));

    const again = () => userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    await again();
    expect(await screen.findByRole("button", { name: "Tentar novamente" })).toBeEnabled();
    file.isLost = false;
    await again();
    expect(await screen.findByRole("img", { name: "A maior receita foi em março." })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Receitas e gastos por mês" })).toHaveFocus();
  });

  it("says a year is empty instead of drawing an empty grid", () => {
    open(0);
    expect(screen.getByText("Sem lançamentos em 2026.")).toBeInTheDocument();
    expect(screen.queryByRole("img")).not.toBeInTheDocument();
  });
});
