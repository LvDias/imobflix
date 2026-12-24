import { render, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { AnswerText, plainText } from "./answer-text";

const show = (text: string) => render(<AnswerText>{text}</AnswerText>).container;

it("draws paragraphs, bold and lists of one level", () => {
  const container = show("Olá, **Ana**.\nTudo bem?\n\n- Bia\n- **Caio**\n\n3. três\n4. quatro");
  expect(container.querySelector("p")?.textContent).toBe("Olá, Ana.\nTudo bem?");
  expect(screen.getByText("Ana").tagName).toBe("STRONG");
  const [bullets, numbers] = screen.getAllByRole("list");
  expect(within(bullets).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["Bia", "Caio"]);
  expect(numbers).toHaveAttribute("start", "3");
});

it("draws a table inside a region with a name, also while its rows are still arriving", () => {
  show("| Cliente | Valor |\n|---|---:|\n| Bia | R$ 10 |");
  const table = within(screen.getByRole("region", { name: "Tabela: Cliente, Valor" }));
  expect(table.getAllByRole("columnheader")).toHaveLength(2);
  expect(table.getByRole("cell", { name: "R$ 10" })).toBeInTheDocument();
  expect(table.getAllByRole("row")).toHaveLength(2);
});

it("draws a title as bold, and everything else as plain text", () => {
  const text = "# Resumo\n<img src=x onerror=alert(1)> [site](https://exemplo.com) _x_ `y`\n11912345678 ana@exemplo.com";
  const container = show(text);
  expect(screen.getByText("Resumo").tagName).toBe("STRONG");
  expect(container.querySelector("img, a, code, em, h1")).toBeNull();
  expect(container).toHaveTextContent("[site](https://exemplo.com) _x_ `y`");
});

it("reads aloud without the marks", () => {
  expect(plainText("**Oi**\n\n- a\n\n| x | y |\n|---|---|\n| 1 | 2 |")).toBe("Oi\na\nx, y\n1, 2");
});
