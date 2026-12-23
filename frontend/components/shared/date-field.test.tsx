import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { businessDate, isValidDate } from "./business-date";
import { DateField } from "./date-field";

afterEach(() => vi.useRealTimers());

function Dated({ onChange = () => {} }: { onChange?: (date: string) => void }) {
  const [date, setDate] = useState("");
  return (
    <DateField
      label="Data"
      shortcuts
      time={{ label: "Horário (opcional)", help: "Sem horário, só fica atrasado no dia seguinte." }}
      value={date}
      onChange={(next) => {
        setDate(next);
        onChange(next);
      }}
    />
  );
}

describe("businessDate", () => {
  it.each([
    ["2026-12-23T02:59:00Z", ["2026-12-22", "2026-12-23", "2026-12-29"]],
    ["2026-12-23T03:00:00Z", ["2026-12-23", "2026-12-24", "2026-12-30"]],
    ["2028-02-28T15:00:00Z", ["2028-02-28", "2028-02-29", "2028-03-06"]],
  ])("uses the day in São Paulo at %s", (now, dates) => {
    vi.useFakeTimers({ now: new Date(now), toFake: ["Date"] });
    expect([businessDate(), businessDate(1), businessDate(7)]).toEqual(dates);
  });
});

describe("isValidDate", () => {
  it.each([
    ["2026-12-22", true],
    ["2028-02-29", true],
    ["2026-02-29", false],
    ["0026-12-22", false],
    ["12026-12-22", false],
    ["incomplete", false],
    ["", false],
  ])("%s is %s", (text, valid) => expect(isValidDate(text)).toBe(valid));
});

describe("DateField", () => {
  it("fills the date with the shortcuts and marks the one in use", async () => {
    vi.useFakeTimers({ now: new Date("2026-12-31T15:00:00Z"), toFake: ["Date"] });
    render(<Dated />);
    const input = screen.getByLabelText("Data");
    expect(input).toHaveAttribute("type", "date");
    for (const [name, date] of [
      ["Hoje", "2026-12-31"],
      ["Amanhã", "2027-01-01"],
      ["Em 7 dias", "2027-01-07"],
    ]) {
      await userEvent.click(screen.getByRole("button", { name }));
      expect(input).toHaveValue(date);
      expect(screen.getByRole("button", { pressed: true })).toHaveAccessibleName(name);
    }
  });

  it("labels the time apart from the date", () => {
    render(<Dated />);
    const time = screen.getByLabelText("Horário (opcional)");
    expect(time).toHaveAttribute("type", "time");
    expect(time).toHaveAccessibleDescription("Sem horário, só fica atrasado no dia seguinte.");
  });

  it("reports a half-typed date while it is typed, and not again when leaving", () => {
    const onChange = vi.fn();
    render(<Dated onChange={onChange} />);
    const input = screen.getByLabelText<HTMLInputElement>("Data");
    Object.defineProperty(input, "validity", { value: { badInput: true } });
    fireEvent.keyUp(input, { key: "1" });
    expect(onChange).toHaveBeenCalledExactlyOnceWith("incomplete");
    fireEvent.blur(input);
    expect(onChange).toHaveBeenCalledExactlyOnceWith("incomplete");
    expect(isValidDate("incomplete")).toBe(false);
  });
});
