import { render, screen } from "@testing-library/react";
import { createRef } from "react";
import { expect, it } from "vitest";
import { FormSteps } from "./form-steps";

it("keeps what was typed on the screen when nothing more can be saved", () => {
  render(
    <FormSteps
      control={{ current: 0, headingRef: createRef(), back: () => {} }}
      steps={[{ title: "Contrato", content: <input aria-label="Início" defaultValue="01/02/2027" /> }]}
      dirty
      pending={false}
      onSave={() => {}}
      footer={<button>Fechar</button>}
    />,
  );
  expect(screen.getByLabelText("Início")).toHaveValue("01/02/2027");
  expect(screen.getAllByRole("button")).toEqual([screen.getByRole("button", { name: "Fechar" })]);
});
