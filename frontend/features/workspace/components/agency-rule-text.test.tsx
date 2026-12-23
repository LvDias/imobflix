import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { AgencyRuleText, knowsRuleVersion } from "./agency-rule-text";

it("keeps the words of version 1, with the deadline shown to the person", () => {
  const { container } = render(<AgencyRuleText version={1} holdDays={90} />);
  // Someone may have accepted these words: a change here means a new version, not a new snapshot.
  expect(Array.from(container.querySelectorAll("h2, p, li"), (part) => part.textContent)).toMatchSnapshot();
});

it("writes a deadline of one day in the singular", () => {
  const { container } = render(<AgencyRuleText version={1} holdDays={1} />);
  expect(container).toHaveTextContent("Negócios retidos: até 1 dia");
  expect(container).not.toHaveTextContent("1 dias");
});

it("asks to reload for a version that this page was not built with", () => {
  render(<AgencyRuleText version={2} holdDays={90} />);
  expect(knowsRuleVersion(1)).toBe(true);
  expect(knowsRuleVersion(2)).toBe(false);
  expect(screen.getByText("Recarregue a página para ler esta versão da regra.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Recarregar" })).toBeInTheDocument();
  expect(screen.queryByRole("heading")).not.toBeInTheDocument();
});
