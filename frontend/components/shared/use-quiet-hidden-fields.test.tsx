import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useEffect } from "react";
import { createPortal } from "react-dom";
import { useForm, type UseFormReturn } from "react-hook-form";
import { afterEach, beforeEach, expect, it } from "vitest";
import { MoneyField } from "./money-field";
import { useQuietHiddenFields } from "./use-quiet-hidden-fields";

type Values = { name: string; price: string };
let form: UseFormReturn<Values>;

function Fields({ inSheet }: { inSheet: boolean; visit: number }) {
  const own = useForm<Values>({ defaultValues: { name: "", price: "" } });
  useEffect(() => {
    form = own;
  }, [own]);
  const fields = (
    <form>
      <input aria-label="Nome" {...own.register("name")} />
      <MoneyField aria-label="Preço" {...own.register("price")} />
    </form>
  );
  return inSheet ? createPortal(fields, document.body) : fields;
}

function App({ mode, inSheet, visit }: { mode: "visible" | "hidden"; inSheet: boolean; visit: number }) {
  useQuietHiddenFields();
  return (
    <Activity mode={mode}>
      <Fields inSheet={inSheet} visit={visit} />
    </Activity>
  );
}

// jsdom has neither checkVisibility nor the focus that leaves by itself what is hidden.
beforeEach(() => {
  HTMLElement.prototype.checkVisibility = function () {
    return this.style.display !== "none" && (this.parentElement?.checkVisibility() ?? true);
  };
});
afterEach(() => {
  Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
});

it.each([
  ["Nome", "name", "Bia Teste", false],
  ["Nome", "name", "Bia Teste", true],
  ["Preço", "price", "400000", false],
  ["Preço", "price", "400000", true],
] as const)("%s: a page hidden with the cursor in the field keeps what was typed (%s, %s, in a sheet: %s)", async (label, name, typed, inSheet) => {
  const { rerender } = render(<App mode="visible" inSheet={inSheet} visit={1} />);
  const field = screen.getByLabelText(label);
  await userEvent.type(field, typed);
  expect(field).toHaveFocus();
  rerender(<App mode="hidden" inSheet={inSheet} visit={1} />);
  // Drawn again while it is hidden: `register` lets go of the input.
  rerender(<App mode="hidden" inSheet={inSheet} visit={2} />);
  await waitFor(() => expect(field.checkVisibility()).toBe(false));
  field.blur();
  expect(form.getValues(name)).toBe(typed);
  rerender(<App mode="visible" inSheet={inSheet} visit={3} />);
  await waitFor(() => expect(screen.getByLabelText(label)).toHaveValue(typed));
  expect(form.getValues(name)).toBe(typed);
});

it("still hears that a field on screen was left", async () => {
  render(<App mode="visible" inSheet={false} visit={1} />);
  await userEvent.type(screen.getByLabelText("Preço"), "400000");
  await userEvent.tab();
  expect(screen.getByLabelText("Preço")).toHaveValue("400.000,00");
  expect(form.getValues("price")).toBe("400.000,00");
});
