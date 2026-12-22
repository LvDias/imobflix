import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Controller, useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";
import { FormField } from "./form-field";
import { formatMoney, invalidMoney, parseMoney } from "./money";
import { MoneyField } from "./money-field";

describe("parseMoney", () => {
  it.each([
    ["1234", 123_400],
    ["1.234", 123_400],
    ["350.000", 35_000_000],
    ["350000", 35_000_000],
    ["350.000,00", 35_000_000],
    ["R$ 350.000,00", 35_000_000],
    ["\u00a0r$\u00a0350.000,00 ", 35_000_000],
    ["350.000,", 35_000_000],
    ["1.234,5", 123_450],
    ["1234,5", 123_450],
    ["1234,", 123_400],
    ["0,07", 7],
    ["0,29", 29],
    ["1.005,10", 100_510],
    ["0", 0],
    ["999.999.999,99", 99_999_999_999],
  ])("reads %s as %i cents", (text, cents) => {
    expect(parseMoney(text)).toBe(cents);
  });

  it.each([
    "", " ", "R$", "abc", "12a", "1,234", "1,2,3", "350,000.00", "1234.56", "1.5", "0.50", "0.500", "1.2.345", "1..234", "1..234,00", "1234.567", "3500.000,00", "12.34.567", "1.25,00", "12.", "-5", "−5", ",50",
    "1e3", "99999999999999999",
  ])("refuses %j", (text) => {
    expect(parseMoney(text)).toBeUndefined();
  });
});

describe("formatMoney", () => {
  it.each([
    [0, "0,00"],
    [7, "0,07"],
    [123_400, "1.234,00"],
    [35_000_050, "350.000,50"],
    [Number.MAX_SAFE_INTEGER, "90.071.992.547.409,91"],
  ])("writes %i cents as %s and reads it back", (cents, text) => {
    expect(formatMoney(cents)).toBe(text);
    expect(parseMoney(text)).toBe(cents);
  });
});

const schema = z.object({
  amount: z.string().transform((text, context) => {
    const cents = parseMoney(text);
    if (cents !== undefined) return cents;
    context.addIssue({ code: "custom", message: invalidMoney });
    return z.NEVER;
  }),
});

function MoneyForm({ controlled, onSave }: { controlled: boolean; onSave: (cents: number) => void }) {
  const { control, formState, handleSubmit, register } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { amount: "" },
  });
  return (
    <form noValidate onSubmit={handleSubmit(({ amount }) => onSave(amount))}>
      <FormField label="Valor em reais" error={formState.errors.amount?.message}>
        {(field) =>
          controlled ? (
            <Controller
              control={control}
              name="amount"
              render={({ field: own }) => <MoneyField {...field} {...own} />}
            />
          ) : (
            <MoneyField {...field} {...register("amount")} />
          )
        }
      </FormField>
      <button>Salvar</button>
    </form>
  );
}

describe.each([
  ["registered", false],
  ["controlled", true],
])("MoneyField, %s", (_kind, controlled) => {
  it("formats only on blur and sends cents", async () => {
    const onSave = vi.fn();
    render(<MoneyForm controlled={controlled} onSave={onSave} />);
    const input = screen.getByLabelText("Valor em reais");
    expect(input).toHaveAttribute("inputmode", "decimal");
    await userEvent.type(input, "1234");
    expect(input).toHaveValue("1234");
    await userEvent.tab();
    expect(input).toHaveValue("1.234,00");
    await userEvent.click(screen.getByRole("button"));
    await waitFor(() => expect(onSave).toHaveBeenCalledExactlyOnceWith(123_400));
  });

  it("sends cents when Enter comes before the blur, and accepts a pasted amount", async () => {
    const onSave = vi.fn();
    render(<MoneyForm controlled={controlled} onSave={onSave} />);
    await userEvent.click(screen.getByLabelText("Valor em reais"));
    await userEvent.paste("R$ 350.000,00");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(onSave).toHaveBeenCalledExactlyOnceWith(35_000_000));
  });

  it("keeps what it cannot read and explains it", async () => {
    const onSave = vi.fn();
    render(<MoneyForm controlled={controlled} onSave={onSave} />);
    const input = screen.getByLabelText("Valor em reais");
    await userEvent.type(input, "1234.56{Enter}");
    await waitFor(() => expect(input).toHaveAccessibleDescription(invalidMoney));
    await userEvent.tab();
    expect(input).toHaveValue("1234.56");
    expect(onSave).not.toHaveBeenCalled();
  });
});
