import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useRef } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { FormSheetFooter, FormSheet } from "./form-sheet";
import { useLateSubmit } from "./late-submit";

const send = vi.fn();
const unsaved = "Nada foi salvo: você saiu antes de a página terminar de carregar.";
let validated: Promise<void> | undefined;

beforeEach(() => {
  send.mockReset();
  validated = undefined;
  window.history.replaceState(null, "", "/agenda");
  toast.dismiss();
});
afterEach(() => void vi.useRealTimers());

function Form({ arriving }: { arriving: boolean }) {
  const form = useRef<HTMLFormElement>(null);
  const { waiting, wait, giveUpProps } = useLateSubmit(form, arriving);
  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!arriving) return send();
    await validated;
    wait();
  };
  return (
    <form ref={form} onSubmit={(event) => void submit(event)} {...giveUpProps}>
      <input aria-label="Valor" />
      <button type="submit">{waiting ? "Salvando…" : "Salvar"}</button>
    </form>
  );
}

// Next hides the page left behind in an Activity, and shows the same one on the way back.
function openForm({ arriving }: { arriving: boolean }) {
  const scene = { arriving, hidden: false, closed: false };
  const page = () => (
    <>
      <Activity mode={scene.hidden ? "hidden" : "visible"}>{!scene.closed && <Form arriving={scene.arriving} />}</Activity>
      <Toaster />
    </>
  );
  const { rerender } = render(page());
  return async (next: Partial<typeof scene>) => {
    Object.assign(scene, next);
    if (next.hidden !== undefined) window.history.pushState(null, "", next.hidden ? "/clientes" : "/agenda");
    await act(async () => rerender(page()));
  };
}

// Long enough for sonner to take a notice away. In steps, because act holds the updates back until it ends.
async function settle() {
  for (let step = 0; step < 10; step++) await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
}

const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));

it("sends the click that waited once, when the list arrives", async () => {
  const change = openForm({ arriving: true });
  await save();
  expect(screen.getByRole("button", { name: "Salvando…" })).toBeInTheDocument();
  expect(send).not.toHaveBeenCalled();
  await change({ arriving: false });
  expect(send).toHaveBeenCalledOnce();
});

it("does not send again when the page comes back, however many times", async () => {
  const change = openForm({ arriving: true });
  await save();
  await change({ arriving: false });
  for (let visit = 0; visit < 2; visit++) {
    await change({ hidden: true });
    await change({ hidden: false });
  }
  expect(send).toHaveBeenCalledOnce();
});

it.each([
  ["while the page is hidden", [{ hidden: true }, { arriving: false }, { hidden: false }]],
  ["together with the way out", [{ hidden: true, arriving: false }, { hidden: false }]],
  ["together with the way back", [{ hidden: true }, { hidden: false, arriving: false }]],
  ["after the page came back", [{ hidden: true }, { hidden: false }, { arriving: false }]],
])("leaving the page drops the click that waits for a list that arrives %s", async (_, steps) => {
  const change = openForm({ arriving: true });
  await save();
  for (const step of steps) await change(step);
  expect(send).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Salvar" })).toBeVisible();
});

it("does not keep a click whose validation ends after the page was left", async () => {
  let validate = () => {};
  validated = new Promise((resolve) => (validate = resolve));
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  await act(async () => validate());
  await change({ arriving: false });
  await change({ hidden: false });
  expect(send).not.toHaveBeenCalled();
});

it("a new click after coming back waits and sends once", async () => {
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  await change({ hidden: false });
  await save();
  await change({ arriving: false });
  expect(send).toHaveBeenCalledOnce();
});

it("says that nothing was saved when the page is left with a click that waits, until it is closed", async () => {
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  expect(await screen.findByText(unsaved)).toBeInTheDocument();
  await change({ hidden: false });
  expect(screen.getAllByText(unsaved)).toHaveLength(1);
  await userEvent.click(screen.getByRole("button", { name: "Fechar" }));
  await waitFor(() => expect(screen.queryByText(unsaved)).not.toBeInTheDocument());
});

it("says it too when the validation ends after the page was left", async () => {
  let validate = () => {};
  validated = new Promise((resolve) => (validate = resolve));
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  await act(async () => validate());
  expect(await screen.findByText(unsaved)).toBeInTheDocument();
});

it("takes the notice away when the same form is saved again", async () => {
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  await screen.findByText(unsaved);
  await change({ hidden: false, arriving: false });
  await save();
  expect(send).toHaveBeenCalledOnce();
  await waitFor(() => expect(screen.queryByText(unsaved)).not.toBeInTheDocument());
});

it("keeps the notice while another form is open, until that one is saved", async () => {
  const change = openForm({ arriving: true });
  await save();
  await change({ hidden: true });
  await screen.findByText(unsaved);
  await change({ hidden: false, closed: true });
  await change({ closed: false, arriving: false });
  await userEvent.type(screen.getByLabelText("Valor"), "1");
  await settle();
  expect(screen.getByText(unsaved)).toBeInTheDocument();
  await save();
  await waitFor(() => expect(screen.queryByText(unsaved)).not.toBeInTheDocument());
});

// Saving asks sonner to take the earlier notice away. It does so two frames later, by the id: a notice born between them
// goes too if the id is the same, even when there was none to take away.
it.each([
  { earlier: "with an earlier notice on the screen", hasEarlier: true },
  { earlier: "with no earlier notice", hasEarlier: false },
])("keeps the notice of a page left right after the click, $earlier", async ({ hasEarlier }) => {
  const change = openForm({ arriving: true });
  if (hasEarlier) {
    await save();
    await change({ hidden: true });
    await screen.findByText(unsaved);
    await change({ hidden: false });
  }
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
  fireEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await act(async () => void vi.advanceTimersToNextFrame());
  await change({ hidden: true });
  await screen.findAllByText(unsaved);
  await act(async () => void vi.advanceTimersToNextFrame());
  await settle();
  expect(screen.getAllByText(unsaved)).toHaveLength(1);
});

it("says it once when two clicks were still being validated", async () => {
  let validate = () => {};
  validated = new Promise((resolve) => (validate = resolve));
  const change = openForm({ arriving: true });
  await save();
  await save();
  await change({ hidden: true });
  await act(async () => validate());
  await settle();
  expect(screen.getAllByText(unsaved)).toHaveLength(1);
});

type Step = Parameters<ReturnType<typeof openForm>>[0];

it.each<{ when: string; before: () => Promise<void>; steps: Step[] }>([
  { when: "no click waits", before: async () => {}, steps: [{ hidden: true }] },
  { when: "the click was already sent", before: save, steps: [{ arriving: false }, { hidden: true }] },
  {
    when: "something changed after the click",
    before: async () => {
      await save();
      await userEvent.type(screen.getByLabelText("Valor"), "1");
    },
    steps: [{ hidden: true }],
  },
  { when: "the form was closed on its own page", before: save, steps: [{ closed: true }] },
])("says nothing when $when", async ({ before, steps }) => {
  const change = openForm({ arriving: true });
  await before();
  for (const step of steps) await change(step);
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
});

it("says nothing when the page is left from the question to discard, which had already dropped the click", async () => {
  const page = (mode: "hidden" | "visible") => (
    <>
      <Activity mode={mode}>
        <FormSheet title="Novo registro" open onOpenChange={() => {}}>
          <Form arriving />
          <FormSheetFooter dirty pending={false}>
            Rodapé
          </FormSheetFooter>
        </FormSheet>
      </Activity>
      <Toaster />
    </>
  );
  const { rerender } = render(page("visible"));
  await save();
  await userEvent.keyboard("{Escape}");
  expect(await screen.findByRole("button", { name: "Descartar" })).toBeInTheDocument();
  window.history.pushState(null, "", "/clientes");
  await act(async () => rerender(page("hidden")));
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
});
