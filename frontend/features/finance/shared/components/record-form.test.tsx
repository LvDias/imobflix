import { onlineManager, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { afterEach, expect, it, vi } from "vitest";
import { FormSheet, SheetPage } from "@/components/shared/form-sheet";
import { useFormSteps } from "@/components/shared/form-steps";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { saveUnanswered } from "../messages";
import { RecordForm } from "./record-form";
import { useLostText } from "./use-lost-text";

vi.mock("next/navigation", () => ({ usePathname: () => "/financeiro/avisos" }));

const book = ["finance", "empresa"];
const lost = "O envio de “Cobrança” pode ter sido salvo. Confira antes de repetir.";

let access = "seen";

type FormProps = { recordId?: string; onSave: () => Promise<unknown>; onRemove?: () => Promise<unknown> };

function Form({ recordId, onSave, onRemove }: FormProps) {
  const form = useForm({ defaultValues: { name: "" } });
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <RecordForm form={form} recordId={recordId} onSave={onSave} done="Salvo." headingRef={headingRef} onClose={() => {}} removal={onRemove && { ...removal, run: onRemove }}>
      <input aria-label="Nome" {...form.register("name")} />
    </RecordForm>
  );
}

const removal = {
  label: "Excluir cobrança",
  title: "Excluir a cobrança?",
  description: "Ela sai da lista.",
  confirmLabel: "Excluir cobrança",
  done: "Cobrança excluída.",
};

function Page({ recordId, onSave, onRemove }: FormProps) {
  const [isOpen, setOpen] = useState(true);
  const { data } = useQuery({ queryKey: book, queryFn: () => access, staleTime: Infinity });
  useLostText("empresa", true);
  if (data !== "seen") return <h1>Financeiro</h1>;
  return (
    <SheetPage value="empresa">
      <button onClick={() => setOpen(true)}>Abrir</button>
      <FormSheet title="Cobrança" open={isOpen} onOpenChange={setOpen}>
        <Form recordId={recordId} onSave={onSave} onRemove={onRemove} />
      </FormSheet>
    </SheetPage>
  );
}

afterEach(() => {
  access = "seen";
  toast.dismiss();
  act(() => onlineManager.setOnline(true));
});

// What is in the same step reaches the page before React draws any of it.
it.each([
  ["the failure, and then the reading", [["failure"], ["reading"]]],
  ["the failure and the reading at once", [["failure", "reading"]]],
  ["the reading and the failure at once", [["reading", "failure"]]],
  // The page speaks 100 ms after the reading, when the first wait of the form (200 ms) is over.
  ["the failure, and the reading 150 ms later", [["failure", "pause"], ["reading"]]],
])("says that it may have been saved when the book leaves after an answer that never came: %s", async (_, steps) => {
  let fail = () => {};
  const onSave = () => new Promise((_resolve, reject) => (fail = () => reject(new TypeError("Failed to fetch"))));
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page onSave={onSave} />
      <Toaster />
    </QueryClientProvider>,
  );
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Salvando…" })).toBeInTheDocument());
  for (const step of steps) {
    await act(async () => {
      for (const answer of step) {
        if (answer === "reading") {
          access = "lost";
          client.setQueryData(book, access);
        } else if (answer === "pause") await new Promise((resolve) => setTimeout(resolve, 150));
        else fail();
        // The form hears its failure, still in the same turn.
        for (let turn = 0; turn < 20; turn++) await Promise.resolve();
      }
      await new Promise((resolve) => setTimeout(resolve));
    });
  }
  expect(await screen.findByText(lost)).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
  expect(screen.getAllByText(lost)).toHaveLength(1);
});

it("says nothing of the first try when the second was saved during the reading, and the form is gone", async () => {
  let read = () => {};
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  const onSave = vi.fn().mockRejectedValueOnce(new TypeError("Failed to fetch")).mockResolvedValue(undefined);
  render(
    <QueryClientProvider client={client}>
      <Page onSave={onSave} />
      <Toaster />
    </QueryClientProvider>,
  );
  vi.spyOn(client, "invalidateQueries").mockImplementationOnce(() => new Promise((resolve) => (read = resolve)));
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText(saveUnanswered)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Salvo.")).toBeInTheDocument();
  access = "lost";
  act(() => void client.setQueryData(book, access));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await act(async () => {
    read();
    await new Promise((resolve) => setTimeout(resolve, 300));
  });
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

const failedToFetch = () => new TypeError("Failed to fetch");
const stale = () => new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", message: "Mudou." } });

const forbidden = () => new ApiError(new Response(null, { status: 403 }), { error: { code: "forbidden", message: "Não." } });

// The first may have been saved, and then it is what makes the second stale.
it.each([
  ["is lost too, with the form on the screen", failedToFetch, "shown"],
  ["is lost too, with the form gone", failedToFetch, "gone"],
  ["is refused, with the form on the screen", stale, "shown"],
  ["is refused, with the form gone", stale, "gone"],
  ["is refused for lack of permission, with the form on the screen", forbidden, "shown"],
])("says once that it may have been saved, and never that it was not, when the second try %s", async (_, failure, place) => {
  const reads: (() => void)[] = [];
  let fail = () => {};
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  const onSave = vi
    .fn<() => Promise<unknown>>()
    .mockRejectedValueOnce(failedToFetch())
    .mockImplementationOnce(() => new Promise((_resolve, reject) => (fail = () => reject(failure()))));
  render(
    <QueryClientProvider client={client}>
      <Page onSave={onSave} />
      <Toaster />
    </QueryClientProvider>,
  );
  vi.spyOn(client, "invalidateQueries").mockImplementation(() => new Promise((resolve) => reads.push(resolve)));
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText(saveUnanswered)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  if (place === "shown") await act(async () => fail());
  access = "lost";
  act(() => void client.setQueryData(book, access));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  if (place === "gone") await act(async () => fail());
  await act(async () => {
    reads.forEach((read) => read());
    await new Promise((resolve) => setTimeout(resolve, 300));
  });
  expect(screen.getAllByText(lost)).toHaveLength(1);
  expect(screen.queryByText(/não foi salva|falhou/)).not.toBeInTheDocument();
});

const tooMany = () => new ApiError(new Response(null, { status: 429 }), { error: { code: "rate_limited", message: "Calma." } });

it.each([
  ["saving", "is refused for lack of permission", forbidden, /permissão/],
  ["saving", "is refused for too many tries", tooMany, /tentativas/],
  ["removal", "is refused for lack of permission", forbidden, /permissão/],
  ["removal", "is refused because the record changed", stale, undefined],
])("goes on saying that a %s may have been done when the next, with the sheet closed, %s", async (write, _, failure, why) => {
  let fail = () => {};
  const isRemoval = write === "removal";
  const send = vi
    .fn<() => Promise<unknown>>()
    .mockRejectedValueOnce(failedToFetch())
    .mockImplementationOnce(() => new Promise((_resolve, reject) => (fail = () => reject(failure()))));
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page recordId="c1" onSave={send} onRemove={send} />
      <Toaster />
    </QueryClientProvider>,
  );
  const attempt = async () => {
    if (!isRemoval) return userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Excluir cobrança" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir cobrança" }));
  };
  await attempt();
  expect(await screen.findByText(/^Não deu para confirmar/)).toBeInTheDocument();
  await attempt();
  await waitFor(() => expect(send).toHaveBeenCalledTimes(2));
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await act(async () => fail());
  const doubt = isRemoval ? /^Não deu para confirmar se “Excluir cobrança” foi feito\./ : lost;
  expect(await screen.findByText(doubt)).toBeInTheDocument();
  if (why) expect(await screen.findByText(why)).toBeInTheDocument();
  expect(screen.queryByText(/falhou|Nada foi excluído/)).not.toBeInTheDocument();
  await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
});

it("without network, fails at once and says why, and nothing goes by itself when it is back", async () => {
  const onSave = vi.fn(() => (onlineManager.isOnline() ? Promise.resolve() : Promise.reject(new TypeError("Failed to fetch"))));
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page onSave={onSave} />
      <Toaster />
    </QueryClientProvider>,
  );
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel");
  onlineManager.setOnline(false);
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText(saveUnanswered)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  expect(screen.getByLabelText("Nome")).toHaveValue("Aluguel");
  await act(async () => {
    onlineManager.setOnline(true);
    await new Promise((resolve) => setTimeout(resolve, 100));
  });
  expect(onSave).toHaveBeenCalledTimes(1);
  expect(screen.queryByText("Salvo.")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Salvo.")).toBeInTheDocument();
  expect(onSave).toHaveBeenCalledTimes(2);
});

it.each(["open", "closed"])("never says that a removal failed when its answer was lost, with the sheet %s", async (sheet) => {
  let fail = () => {};
  const onRemove = () => new Promise((_resolve, reject) => (fail = () => reject(new TypeError("Failed to fetch"))));
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  const reading = vi.spyOn(client, "invalidateQueries");
  render(
    <QueryClientProvider client={client}>
      <Page onSave={() => Promise.resolve()} onRemove={onRemove} />
      <Toaster />
    </QueryClientProvider>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Excluir cobrança" }));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir cobrança" }));
  await screen.findByRole("button", { name: "Aguarde…" });
  if (sheet === "closed") {
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  }
  await act(async () => fail());
  const doubt = "Não deu para confirmar se “Excluir cobrança” foi feito. Verifique sua conexão e confira antes de repetir.";
  expect((await screen.findByText(doubt)).closest("[data-sonner-toast]") !== null).toBe(sheet === "closed");
  expect(screen.queryByText(/falhou|Não foi possível/)).not.toBeInTheDocument();
  expect(reading).toHaveBeenCalledWith({ queryKey: ["finance"] });
  // What the form still waits for after the reading would speak in the next test.
  await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
});

it.each([
  ["with the failure", 0],
  ["150 ms later", 150],
])("says that the removal may have been done, and that the text is gone, when the book leaves %s", async (_, delay) => {
  let fail = () => {};
  const onRemove = () => new Promise((_resolve, reject) => (fail = () => reject(new TypeError("Failed to fetch"))));
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page recordId="c1" onSave={() => Promise.resolve()} onRemove={onRemove} />
      <Toaster />
    </QueryClientProvider>,
  );
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Excluir cobrança" }));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir cobrança" }));
  await screen.findByRole("button", { name: "Aguarde…" });
  await act(async () => {
    fail();
    await new Promise((resolve) => setTimeout(resolve, delay));
  });
  access = "lost";
  act(() => void client.setQueryData(book, access));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  const removal = /^Não deu para confirmar se “Excluir cobrança” foi feito\./;
  const text = "O que você digitou não foi salvo.";
  expect(await screen.findByText(removal)).toBeInTheDocument();
  expect(await screen.findByText(text)).toBeInTheDocument();
  await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
  for (const said of [removal, text]) expect(screen.getAllByText(said)).toHaveLength(1);
});

it.each([
  ["takes the doubt of a closed sheet away when the same record is saved, and not the one of its removal", "c1"],
  ["keeps the doubt of a new record when another one is saved", undefined],
])("%s", async (_, recordId) => {
  const answers: { fail: () => void }[] = [];
  const lose = () => new Promise((_resolve, reject) => answers.push({ fail: () => reject(new TypeError("Failed to fetch")) }));
  const onSave = vi.fn<() => Promise<unknown>>().mockImplementationOnce(lose).mockResolvedValue(undefined);
  const client = createQueryClient();
  client.setQueryData(book, "seen");
  render(
    <QueryClientProvider client={client}>
      <Page recordId={recordId} onSave={onSave} onRemove={lose} />
      <Toaster />
    </QueryClientProvider>,
  );
  const leave = async () => {
    await userEvent.keyboard("{Escape}");
    const discard = screen.queryByRole("button", { name: "Descartar" });
    if (discard) await userEvent.click(discard);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await act(async () => answers.at(-1)?.fail());
  };
  await userEvent.click(screen.getByRole("button", { name: "Excluir cobrança" }));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir cobrança" }));
  await screen.findByRole("button", { name: "Aguarde…" });
  await leave();
  const lostRemoval = /^Não deu para confirmar se “Excluir cobrança” foi feito\./;
  expect(await screen.findByText(lostRemoval)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  await userEvent.type(await screen.findByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await leave();
  expect(await screen.findByText(lost)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  await userEvent.type(await screen.findByLabelText("Nome"), "Aluguel");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Salvo.")).toBeInTheDocument();
  if (recordId) await waitFor(() => expect(screen.queryByText(lost)).not.toBeInTheDocument());
  else expect(screen.getByText(lost)).toBeInTheDocument();
  expect(screen.getByText(lostRemoval)).toBeInTheDocument();
});

function Steps({ onSave }: { onSave: (values: { name: string; note: string }) => Promise<unknown> }) {
  const form = useForm({ defaultValues: { name: "", note: "" } });
  const headingRef = useRef<HTMLHeadingElement>(null);
  const control = useFormSteps(form, [["name"], ["note"]]);
  return (
    <RecordForm
      form={form}
      onSave={onSave}
      done="Salvo."
      headingRef={headingRef}
      onClose={() => {}}
      steps={{
        control,
        items: [
          { title: "Conta", content: <input aria-label="Nome" {...form.register("name", { required: true })} /> },
          { title: "Texto", content: <input aria-label="Nota" {...form.register("note")} /> },
        ],
      }}
    />
  );
}

it("saves only in the last step, and goes back to the step of the field that the API refused", async () => {
  const response = new Response(null, { status: 422 });
  const refusal = new ApiError(response, { error: { code: "validation", message: "Já existe.", field: "name" } });
  const onSave = vi.fn().mockRejectedValueOnce(refusal).mockResolvedValue(undefined);
  render(
    <QueryClientProvider client={createQueryClient()}>
      <FormSheet title="Cobrança" open onOpenChange={() => {}}>
        <Steps onSave={onSave} />
      </FormSheet>
      <Toaster />
    </QueryClientProvider>,
  );
  const pressReady = async (name: string) => {
    await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
    await userEvent.click(screen.getByRole("button", { name }));
  };
  await pressReady("Continuar");
  await waitFor(() => expect(screen.getByLabelText("Nome")).toHaveFocus());
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel{Enter}");
  await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "Texto" })).toHaveFocus());
  await userEvent.type(screen.getByLabelText("Nota"), "Sala");
  await pressReady("Voltar");
  expect(screen.getByLabelText("Nome")).toHaveValue("Aluguel");
  await pressReady("Continuar");
  expect(onSave).not.toHaveBeenCalled();
  await pressReady("Salvar");
  await waitFor(() => expect(screen.getByLabelText("Nome")).toHaveFocus());
  expect(screen.getByLabelText("Nome")).toBeVisible();
  await pressReady("Continuar");
  await pressReady("Salvar");
  expect(await screen.findByText("Salvo.")).toBeInTheDocument();
  expect(onSave.mock.calls.map(([values]) => values)).toEqual(Array(2).fill({ name: "Aluguel", note: "Sala" }));
});

it("is in the step of the field that the API refused while the person was on another page", async () => {
  const response = new Response(null, { status: 422 });
  const refusal = new ApiError(response, { error: { code: "validation", message: "Já existe.", field: "name" } });
  const { promise, reject } = Promise.withResolvers<void>();
  const client = createQueryClient();
  const page = (mode: "visible" | "hidden") => (
    <QueryClientProvider client={client}>
      <Activity mode={mode}>
        <FormSheet title="Cobrança" open onOpenChange={() => {}}>
          <Steps onSave={() => promise} />
        </FormSheet>
      </Activity>
    </QueryClientProvider>
  );
  const { rerender } = render(page("visible"));
  await userEvent.type(screen.getByLabelText("Nome"), "Aluguel{Enter}");
  await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
  rerender(page("hidden"));
  await act(async () => {
    reject(refusal);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  rerender(page("visible"));
  await waitFor(() => expect(screen.getByLabelText("Nome")).toBeVisible());
  expect(screen.getByLabelText("Nota")).not.toBeVisible();
});
