import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useRef } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { useLateSubmit } from "./late-submit";

const send = vi.fn();
let validated: Promise<void> | undefined;

beforeEach(() => {
  send.mockReset();
  validated = undefined;
});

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
      <button type="submit">{waiting ? "Salvando…" : "Salvar"}</button>
    </form>
  );
}

// Next hides the page left behind in an Activity, and shows the same one on the way back.
function openForm({ arriving }: { arriving: boolean }) {
  const scene = { arriving, hidden: false };
  const page = () => (
    <Activity mode={scene.hidden ? "hidden" : "visible"}>
      <Form arriving={scene.arriving} />
    </Activity>
  );
  const { rerender } = render(page());
  return async (next: Partial<typeof scene>) => {
    Object.assign(scene, next);
    await act(async () => rerender(page()));
  };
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
