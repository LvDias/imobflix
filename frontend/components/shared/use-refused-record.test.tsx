import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import { useEffect, useState } from "react";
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

const now = { refuse: () => {} };

// Typed in and sending.
function Form() {
  const [isSending, setIsSending] = useState(true);
  const saidLate = useLateFailure();
  useEffect(() => {
    now.refuse = () => {
      if (!saidLate(forbidden)) setIsSending(false);
    };
  });
  return <FormSheetFooter dirty pending={isSending} />;
}

function Page() {
  const { data } = useQuery({ queryKey, queryFn: () => "seen", staleTime: Infinity });
  const isShown = data === "seen";
  useErasedRecord(queryKey, isShown, data === "lost" ? "gone" : undefined);
  if (!isShown) return <h1>Imóvel</h1>;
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
