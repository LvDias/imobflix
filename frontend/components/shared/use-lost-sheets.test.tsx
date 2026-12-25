import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { toast } from "sonner";
import { afterEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { FormSheet, FormSheetFooter, SheetPage } from "./form-sheet";
import { createQueryClient } from "./providers";
import { useLostSheets } from "./use-lost-sheets";

vi.mock("next/navigation", () => ({ usePathname: () => "/financeiro/avisos" }));

const lost = "O que você digitou não foi salvo.";
const reading = ["finance", "empresa"];
const wait = (time: number) => act(() => new Promise((resolve) => setTimeout(resolve, time)));

// The sheet was typed in. `answer` closes it, as a form does once it is saved.
function open() {
  const client = createQueryClient();
  const now = { answer: () => {}, lose: () => {} };
  function Page() {
    const [state, setState] = useState<"typed" | "sending" | "saved" | "gone">("typed");
    useLostSheets("empresa", true, () => true);
    now.answer = () => setState("saved");
    now.lose = () => setState("gone");
    if (state === "gone") return null;
    return (
      <SheetPage value="empresa">
        <FormSheet title="Cobrança" open={state !== "saved"} onOpenChange={() => {}}>
          <form
            onSubmit={(event) => {
              event.preventDefault();
              setState("sending");
            }}
          >
            <FormSheetFooter dirty pending={state === "sending"} />
          </form>
        </FormSheet>
      </SheetPage>
    );
  }
  render(
    <QueryClientProvider client={client}>
      <Page />
      <Toaster />
    </QueryClientProvider>,
  );
  return { now, read: () => act(() => void client.setQueryData(reading, "read")) };
}

afterEach(() => void toast.dismiss());

it("says nothing when a reading arrives and the person saves right after it, with the answer still to come", async () => {
  const { read } = open();
  read();
  fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await wait(200);
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

it("says nothing when it is even saved before the page draws the reading", async () => {
  const { now, read } = open();
  read();
  fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
  act(() => now.answer());
  await wait(200);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

it("says that the text is gone, once, when the reading takes the sheet away", async () => {
  const { now, read } = open();
  read();
  act(() => now.lose());
  await wait(200);
  expect(screen.getAllByText(lost)).toHaveLength(1);
});
