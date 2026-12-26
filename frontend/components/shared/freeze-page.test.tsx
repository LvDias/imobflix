import { render } from "@testing-library/react";
import { Tag } from "lucide-react";
import { expect, it } from "vitest";
import userEvent from "@testing-library/user-event";
import { SecondStepField } from "@/features/security/components/second-step-field";
import { BlockField } from "./block-field";
import { freezePage } from "./freeze-page";

it("keeps the choices of the copy as they were, out of reach of a tap", () => {
  const options = ["Venda", "Locação"].map((label) => ({ value: label, label, icon: Tag }));
  const { container } = render(
    <>
      <BlockField legend="Finalidade" name="purpose" groups={[{ options }]} />
      <input type="checkbox" defaultChecked />
      <input type="text" defaultValue="Centro" />
    </>,
  );
  container.querySelector<HTMLInputElement>("[value=Locação]")!.click();
  const copy = freezePage().copies.find((node) => node.querySelector("fieldset"))!;
  const [sale, rent, checkbox, text] = copy.querySelectorAll("input");
  for (const input of [sale, checkbox]) input.click();
  expect([sale.checked, rent.checked, checkbox.checked]).toEqual([false, true, true]);
  expect([sale.disabled, rent.disabled, checkbox.disabled]).toEqual([true, true, true]);
  // A text goes on being copied.
  expect([text.value, text.disabled, text.readOnly]).toEqual(["Centro", false, true]);
});

it.each(["app", "recovery"] as const)("leaves no typed code in the copy: %s", async (kind) => {
  const { container } = render(<SecondStepField kind={kind} input={{}} onKind={() => {}} />);
  const typed = container.querySelector("input")!;
  await userEvent.type(typed, "123456");
  expect(typed).toHaveValue("123456");
  const copy = freezePage().copies.flatMap((node) => [...node.querySelectorAll("input")])[0];
  expect(copy).toHaveValue("");
  expect(copy.outerHTML).not.toContain("123456");
});

it("lets the text of a sheet that was leaving be copied", () => {
  render(
    <div role="dialog">
      <div inert data-dirty>
        <textarea defaultValue="Ligar amanhã" />
      </div>
    </div>,
  );
  const text = freezePage().copies.flatMap((node) => [...node.querySelectorAll("textarea")])[0];
  expect(text).toHaveValue("Ligar amanhã");
  expect(text.closest("[inert]")).toBeNull();
});

it("opens, in the copy, only the closed row that has typed text", () => {
  render(
    <>
      <div data-row-content hidden id="typed">
        <form data-typed>
          <textarea defaultValue="rascunho" />
        </form>
      </div>
      <div data-row-content hidden id="sending">
        <form data-sending>
          <textarea defaultValue="a caminho" />
        </form>
      </div>
      <div data-row-content hidden id="other">
        saved
      </div>
    </>,
  );
  const copies = freezePage().copies.flatMap((node) => [node, ...node.querySelectorAll("*")]);
  expect(copies.find((node) => node.id === "typed")).not.toHaveAttribute("hidden");
  expect(copies.find((node) => node.id === "sending")).not.toHaveAttribute("hidden");
  expect(copies.find((node) => node.id === "other")).toHaveAttribute("hidden");
});
