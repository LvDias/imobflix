import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Money } from "./money-text";

function show(money: React.ReactElement) {
  const { container } = render(money);
  const text = (hidden: string) => {
    const copy = container.cloneNode(true) as HTMLElement;
    copy.querySelectorAll(hidden).forEach((node) => node.remove());
    return copy.textContent;
  };
  return { seen: text(".sr-only"), heard: text("[aria-hidden]"), red: container.querySelector(".text-destructive") !== null };
}

describe("Money", () => {
  it("shows a negative balance with the real minus, in words for screen readers", () => {
    expect(show(<Money cents={-123_456} />)).toEqual({ seen: "−R$ 1.234,56", heard: "menos R$ 1.234,56", red: true });
  });

  it("shows the direction of an entry without calling it an error", () => {
    expect(show(<Money cents={5} sign="−" />)).toEqual({ seen: "−R$ 0,05", heard: "menos R$ 0,05", red: false });
    expect(show(<Money cents={150_000} sign="+" />)).toEqual({ seen: "+R$ 1.500,00", heard: "mais R$ 1.500,00", red: false });
  });

  it("shows zero without a sign", () => {
    expect(show(<Money cents={0} sign="−" />)).toEqual({ seen: "R$ 0,00", heard: "R$ 0,00", red: false });
  });
});
