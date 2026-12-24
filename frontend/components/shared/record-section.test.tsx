import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { RecordSection, SectionJump } from "./record-section";

it("goes to the chosen section, and nowhere without one", async () => {
  render(
    <>
      <SectionJump sections={[{ id: "precos", title: "Preços" }]} />
      <RecordSection id="precos" title="Preços">
        Conteúdo
      </RecordSection>
    </>,
  );
  const go = screen.getByRole("button", { name: /^Ir/ });
  await userEvent.click(go);
  expect(go).toHaveFocus();
  await userEvent.selectOptions(screen.getByLabelText("Ir para"), "Preços");
  await userEvent.click(go);
  expect(screen.getByRole("heading", { name: "Preços" })).toHaveFocus();
});
