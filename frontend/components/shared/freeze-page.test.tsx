import { render } from "@testing-library/react";
import { Tag } from "lucide-react";
import { expect, it } from "vitest";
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
