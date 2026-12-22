import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { createQueryClient } from "./providers";
import { SensitiveField } from "./sensitive-field";

const client = createQueryClient();

const person = (recordId: string, document: string) => (
  <QueryClientProvider client={client}>
    <SensitiveField
      recordId={recordId}
      label="CPF"
      name="document"
      reveal={async () => document}
      saved={{ type: "cpf", ending: document.slice(-2) }}
      editing={false}
      onEdit={() => {}}
      onCancel={() => {}}
    >
      {() => null}
    </SensitiveField>
  </QueryClientProvider>
);

it("forgets a revealed value when the person changes", async () => {
  const { rerender } = render(person("ana", "52998224725"));
  await userEvent.click(screen.getByRole("button", { name: "Mostrar CPF" }));
  expect(await screen.findByText("529.982.247-25")).toBeInTheDocument();
  rerender(person("bia", "11144477735"));
  expect(screen.queryByText("529.982.247-25")).not.toBeInTheDocument();
  expect(screen.getByText("terminado em 35")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Mostrar CPF" }));
  expect(await screen.findByText("111.444.777-35")).toBeInTheDocument();
});
