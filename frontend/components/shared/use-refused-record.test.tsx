import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { afterEach, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { FormSheet, FormSheetFooter, SheetPage, useLateFailure } from "./form-sheet";
import { createQueryClient } from "./providers";
import { useErasedRecord } from "./use-refused-record";

const queryKey = ["properties", "record", "1"];
const lost = "O que você digitou não foi salvo.";
const late = "O envio de “Editar” falhou.";
const forbidden = new ApiError(new Response(null, { status: 403 }), {
  error: { code: "forbidden", field: null, message: "Você não pode mudar isto." },
});

const mayBeSaved = (name: string) => `O envio de “${name}” pode ter sido salvo. Confira antes de repetir.`;

const now: { refuse: (error?: Error) => void } = { refuse: () => {} };

// Typed in and sending.
function Form() {
  const [isSending, setIsSending] = useState(true);
  const saidLate = useLateFailure();
  useEffect(() => {
    now.refuse = (error = forbidden) => {
      if (!saidLate(error)) setIsSending(false);
    };
  });
  return <FormSheetFooter dirty pending={isSending} />;
}

// The same, straight on the page.
function Comment() {
  const [isSending, setIsSending] = useState(true);
  const formRef = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(undefined, { name: "Comentário", formRef });
  useEffect(() => {
    now.refuse = (error = forbidden) => {
      if (!saidLate(error)) setIsSending(false);
    };
  });
  return (
    <main>
      <form ref={formRef} data-sending={isSending || undefined}>
        <textarea aria-label="Comentário" />
      </form>
    </main>
  );
}

function Page({ inSheet = true }) {
  const { data } = useQuery({ queryKey, queryFn: () => "seen", staleTime: Infinity });
  const isShown = data === "seen";
  useErasedRecord(queryKey, isShown, data === "lost" ? "gone" : undefined);
  if (!isShown) return <h1>Imóvel</h1>;
  if (!inSheet) return <Comment />;
  return (
    <SheetPage value="1">
      <FormSheet title="Editar" open onOpenChange={() => {}}>
        <Form />
      </FormSheet>
    </SheetPage>
  );
}

afterEach(() => void toast.dismiss());

// What is in the same step reaches the page before React draws any of it.
it.each([
  ["the refusal, and then the reading", [["refusal"], ["reading"]], lost, late],
  ["the refusal and the reading at once", [["refusal", "reading"]], lost, late],
  ["the reading and the refusal at once", [["reading", "refusal"]], lost, late],
  ["the reading, and then the refusal", [["reading"], ["refusal"]], late, lost],
])("says once that what was typed is gone: %s", async (_, steps, said, unsaid) => {
  const client = createQueryClient();
  client.setQueryData(queryKey, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page />
      <Toaster />
    </QueryClientProvider>,
  );
  for (const step of steps) {
    await act(async () => {
      for (const answer of step) {
        if (answer === "refusal") now.refuse();
        else client.setQueryData(queryKey, "lost");
      }
      // React Query tells the page in a turn of its own.
      await new Promise((resolve) => setTimeout(resolve));
    });
  }
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(screen.getAllByText(said)).toHaveLength(1);
  expect(screen.queryByText(unsaid)).not.toBeInTheDocument();
});

const orders = [["failure", "reading"], ["reading", "failure"]];
it.each([
  ...orders.map((order) => ({ order, inSheet: true, error: new TypeError("Failed to fetch"), said: mayBeSaved("Editar") })),
  ...orders.map((order) => ({ order, inSheet: false, error: new TypeError("Failed to fetch"), said: mayBeSaved("Comentário") })),
  ...orders.map((order) => ({ order, inSheet: false, error: forbidden, said: lost })),
])("says what became of the text in the same turn: $order, in a sheet: $inSheet, $said", async ({ order, inSheet, error, said }) => {
  const client = createQueryClient();
  client.setQueryData(queryKey, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page inSheet={inSheet} />
      <Toaster />
    </QueryClientProvider>,
  );
  if (!inSheet) await userEvent.type(screen.getByLabelText("Comentário"), "Visita");
  await act(async () => {
    for (const answer of order) {
      if (answer === "failure") now.refuse(error);
      else client.setQueryData(queryKey, "lost");
    }
    await new Promise((resolve) => setTimeout(resolve));
  });
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(document.querySelectorAll("[data-sonner-toast]")).toHaveLength(1);
});
