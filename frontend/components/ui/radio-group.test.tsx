import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { RadioGroup, RadioGroupItem } from "./radio-group";

const onValueChange = vi.fn();
const option = (name: string) => screen.getByRole("radio", { name });

function open() {
  onValueChange.mockReset();
  render(
    <RadioGroup defaultValue="a" onValueChange={onValueChange}>
      {["a", "b", "c"].map((value) => (
        <RadioGroupItem key={value} value={value} aria-label={value} />
      ))}
    </RadioGroup>,
  );
  option("a").focus();
}

it.each(["released before the focus moves", "still down when the focus moves"])("an arrow marks the option it leads to: %s", async (when) => {
  open();
  const isQuick = when.startsWith("released");
  fireEvent.keyDown(option("a"), { key: "ArrowDown" });
  if (isQuick) fireEvent.keyUp(option("a"), { key: "ArrowDown" });
  await waitFor(() => expect(option("b")).toHaveFocus());
  await waitFor(() => expect(option("b")).toBeChecked());
  if (!isQuick) fireEvent.keyUp(option("b"), { key: "ArrowDown" });
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(onValueChange).toHaveBeenCalledExactlyOnceWith("b");
});

it("an arrow with another key held, or leaving by Tab, marks nothing", async () => {
  open();
  fireEvent.keyDown(option("a"), { key: "ArrowDown", altKey: true });
  fireEvent.keyUp(option("a"), { key: "ArrowDown" });
  await userEvent.tab();
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(option("a")).toBeChecked();
  expect(onValueChange).not.toHaveBeenCalled();
});
