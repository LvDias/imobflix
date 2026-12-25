import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { afterEach, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { beforeSending, FormSheet, FormSheetFooter, SheetPage, useLateFailure } from "./form-sheet";
import { createQueryClient } from "./providers";
import { useErasedRecord } from "./use-refused-record";

const queryKey = ["properties", "record", "1"];
const lost = "O que você digitou não foi salvo.";
const late = "O envio de “Editar” falhou.";
const forbidden = new ApiError(new Response(null, { status: 403 }), {
  error: { code: "forbidden", field: null, message: "Você não pode mudar isto." },
});

const mayBeSaved = (name: string) => `O envio de “${name}” pode ter sido salvo. Confira antes de repetir.`;

const network = new TypeError("Failed to fetch");
const after = "O que você digitou depois não foi salvo.";
const now: { refuse: (error?: Error) => void; fail: (error: Error) => void } = { refuse: () => {}, fail: () => {} };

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
  ...orders.map((order) => ({ order, inSheet: true, error: network, said: mayBeSaved("Editar") })),
  ...orders.map((order) => ({ order, inSheet: false, error: network, said: mayBeSaved("Comentário") })),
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

// A comment on the page and a sheet of the same record, both with something typed.
function Both({ own }: { own?: string }) {
  const { data } = useQuery({ queryKey, queryFn: () => "seen", staleTime: Infinity });
  const isShown = data === "seen";
  useErasedRecord(queryKey, isShown, isShown ? undefined : "gone");
  if (!isShown) return <h1>Imóvel</h1>;
  return (
    <>
      <Comment />
      <SheetPage value="1">
        <FormSheet title="Dados de Bia" noticeName="Editar dados" open onOpenChange={() => {}}>
          <SheetForm own={own} />
        </FormSheet>
      </SheetPage>
    </>
  );
}

function SheetForm({ own }: { own?: string }) {
  const saidLate = useLateFailure(own);
  useEffect(() => {
    now.fail = saidLate;
  });
  return (
    <form>
      <input aria-label="Campo" />
      <FormSheetFooter dirty pending={false} />
    </form>
  );
}

const conflict = new ApiError(new Response(null, { status: 409 }), {
  error: { code: "conflict", field: null, message: "Mudou." },
});
const own = "Pode enviar de novo: o pedido não se repete.";

it.each<{ name: string; own?: string; act: () => void | Promise<unknown>; said: string }>([
  {
    name: "the comment had no answer and the sheet was only typed in",
    act: () => now.refuse(network),
    said: `${mayBeSaved("Comentário")} ${after}`,
  },
  {
    name: "neither had an answer",
    act: () => {
      now.refuse(network);
      now.fail(network);
    },
    said: `${mayBeSaved("Editar dados")} ${mayBeSaved("Comentário")}`,
  },
  {
    name: "the next try was refused",
    act: () => {
      now.refuse(network);
      now.fail(network);
      now.fail(conflict);
    },
    said: `${mayBeSaved("Editar dados")} ${mayBeSaved("Comentário")}`,
  },
  {
    name: "the sheet has a text of its own",
    own,
    act: () => {
      now.refuse(network);
      now.fail(network);
    },
    said: `${own} ${mayBeSaved("Comentário")}`,
  },
  {
    name: "it was typed in again after the lost answer",
    act: async () => {
      now.refuse(network);
      now.fail(network);
      fireEvent.input(screen.getByLabelText("Campo"), { target: { value: "depois" } });
    },
    said: `${mayBeSaved("Editar dados")} ${mayBeSaved("Comentário")} ${after}`,
  },
  {
    name: "what failed was only a reading before the sending",
    act: async () => {
      now.refuse(network);
      now.fail(await beforeSending(Promise.reject(new TypeError("Failed to fetch"))).catch((error: Error) => error));
    },
    said: `${mayBeSaved("Comentário")} ${after}`,
  },
])("says all that was lost, and only what it knows: $name", async ({ own, act: happen, said }) => {
  const client = createQueryClient();
  client.setQueryData(queryKey, "seen");
  render(
    <QueryClientProvider client={client}>
      <Both own={own} />
      <Toaster />
    </QueryClientProvider>,
  );
  fireEvent.focus(screen.getByLabelText("Comentário"));
  fireEvent.input(screen.getByLabelText("Comentário"), { target: { value: "Visita" } });
  await act(async () => void (await happen()));
  act(() => void client.setQueryData(queryKey, "lost"));
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(document.querySelectorAll("[data-sonner-toast]")).toHaveLength(1);
});
