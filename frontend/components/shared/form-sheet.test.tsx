import { Activity, useEffect, useState } from "react";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { ApiError } from "@/lib/api/client";
import { FormSheet, FormSheetFooter, useAfterSuccess, useLateFailure } from "./form-sheet";
import { changeNotSaved } from "./messages";

function NameForm({ onDone }: { onDone: () => void }) {
  const [name, setName] = useState("");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onDone();
      }}
    >
      <input aria-label="Nome" value={name} onChange={(event) => setName(event.target.value)} />
      <FormSheetFooter dirty={name !== ""} pending={false} />
    </form>
  );
}

function Example() {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet trigger={<button>Editar contato</button>} title="Contato" open={open} onOpenChange={setOpen}>
      <NameForm onDone={() => setOpen(false)} />
    </FormSheet>
  );
}

async function openSheet() {
  render(<Example />);
  await userEvent.click(screen.getByRole("button", { name: "Editar contato" }));
  return screen.findByRole("dialog", { name: "Contato" });
}

const expectClosed = async () => {
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("button", { name: "Editar contato" })).toHaveFocus());
};

describe("FormSheet", () => {
  it("lets the keyboard scroll a sheet that is only read, without one more stop in a form", async () => {
    const { unmount } = render(
      <FormSheet title="Regra" open startsAtTitle readOnly onOpenChange={() => undefined}>
        <p>Texto longo</p>
      </FormSheet>,
    );
    await waitFor(() => expect(screen.getByRole("heading", { name: "Regra" })).toHaveFocus());
    await userEvent.tab();
    expect(screen.getByRole("region", { name: "Regra" })).toHaveFocus();
    unmount();
    await openSheet();
    expect(screen.queryByRole("region")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Nome")).toHaveFocus();
  });

  it("stays above the keyboard of the iPhone, which covers the page instead of making it smaller", async () => {
    const area = Object.assign(new EventTarget(), { height: window.innerHeight, offsetTop: 0, scale: 1 });
    const setArea = (height: number, offsetTop: number) =>
      act(() => {
        Object.assign(area, { height, offsetTop });
        area.dispatchEvent(new Event("resize"));
      });
    const scrollIntoView = vi.fn();
    vi.stubGlobal("visualViewport", area);
    vi.stubGlobal("matchMedia", () => Object.assign(new EventTarget(), { matches: false }));
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrollIntoView;
    try {
      const sheet = await openSheet();
      expect(sheet.style.bottom).toBe("");
      setArea(window.innerHeight - 24, 0);
      expect(sheet.style.bottom).toBe("");
      setArea(300, 100);
      expect(sheet).toHaveStyle({ maxHeight: "300px", bottom: `${window.innerHeight - 400}px` });
      expect(scrollIntoView.mock.contexts).toEqual([screen.getByLabelText("Nome")]);
      setArea(window.innerHeight, 0);
      expect(sheet.style.bottom).toBe("");
      expect(sheet.style.maxHeight).toBe("");
      expect(scrollIntoView).toHaveBeenCalledTimes(1);
    } finally {
      Element.prototype.scrollIntoView = original;
      vi.unstubAllGlobals();
    }
  });

  it("closes at once when nothing was typed", async () => {
    await openSheet();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await expectClosed();
  });

  it.each([
    ["Esc", () => userEvent.keyboard("{Escape}")],
    ["Cancelar", () => userEvent.click(screen.getByRole("button", { name: "Cancelar" }))],
    ["Fechar", () => userEvent.click(screen.getByRole("button", { name: "Fechar" }))],
  ])("asks before %s discards what was typed", async (_way, leave) => {
    await openSheet();
    await userEvent.type(screen.getByLabelText("Nome"), "Ana");
    await leave();
    await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByLabelText("Nome")).toHaveValue("Ana");

    await leave();
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await expectClosed();
    await userEvent.click(screen.getByRole("button", { name: "Editar contato" }));
    expect(await screen.findByLabelText("Nome")).toHaveValue("");
  });

  it("asks when Esc comes right after typing, before effects run", async () => {
    await openSheet();
    const input = screen.getByLabelText<HTMLInputElement>("Nome");
    const react = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const actEnvironment = react.IS_REACT_ACT_ENVIRONMENT;
    react.IS_REACT_ACT_ENVIRONMENT = false;
    try {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "A");
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await Promise.resolve();
      expect(input).toHaveValue("A");
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeVisible();
      expect(input).toHaveValue("A");
    } finally {
      react.IS_REACT_ACT_ENVIRONMENT = actEnvironment;
    }
  });

  it("takes the question away when there is nothing left to discard", async () => {
    const onOpenChange = vi.fn();
    const sheet = (dirty: boolean) => (
      <FormSheet title="Contato" open onOpenChange={onOpenChange}>
        <input aria-label="Nome" />
        <FormSheetFooter dirty={dirty} pending={false} />
      </FormSheet>
    );
    const { rerender } = render(sheet(true));
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    rerender(sheet(false));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("dialog", { name: "Contato" })).toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenCalledExactlyOnceWith(false);
  });

  it.each([
    ["is still there on the way back", true],
    ["is gone on the way back when there is nothing left to discard", false],
  ])("the question of a page left behind %s", async (_, stillDirty) => {
    const page = (mode: "visible" | "hidden", dirty: boolean) => (
      <Activity mode={mode}>
        <FormSheet title="Contato" open onOpenChange={() => undefined}>
          <input aria-label="Nome" />
          <FormSheetFooter dirty={dirty} pending={false} />
        </FormSheet>
      </Activity>
    );
    const { rerender } = render(page("visible", true));
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    rerender(page("hidden", true));
    rerender(page("hidden", stillDirty));
    rerender(page("visible", stillDirty));
    if (stillDirty) {
      await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      await userEvent.keyboard("{Escape}");
      expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    } else await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByLabelText("Nome")).toBeInTheDocument();
  });

  it("closes without asking after a save", async () => {
    await openSheet();
    await userEvent.type(screen.getByLabelText("Nome"), "Ana");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await expectClosed();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("takes nothing more while it leaves, says that it was saved, and gives the focus back", async () => {
    const { gone } = holdLeavingSheets();
    render(<Toaster />);
    const sheet = await openSheet();
    const save = screen.getByRole("button", { name: "Salvar" });
    // Open, it takes everything, also after a save that keeps it there.
    expect(save.closest("[inert]")).toBeNull();
    await userEvent.type(screen.getByLabelText("Nome"), "Ana");
    act(() => void toast.success("Contato salvo."));
    await userEvent.click(save);
    expect(sheet).toHaveAttribute("data-state", "closed");
    expect(save.closest("[inert]")).not.toBeNull();
    // The sheet itself is still there for the press, or it would reach the page behind.
    expect(sheet.closest("[inert]")).toBeNull();
    expect((await screen.findByText("Contato salvo.")).closest("[inert], [aria-hidden=true]")).toBeNull();
    await gone(sheet);
    await expectClosed();
  });

  it("takes everything again when it opens before it has left", async () => {
    holdLeavingSheets();
    const { rerender } = render(<FormSheet title="Contato" open onOpenChange={() => {}}><input aria-label="Nome" /></FormSheet>);
    const field = screen.getByLabelText("Nome");
    rerender(<FormSheet title="Contato" open={false} onOpenChange={() => {}}><input aria-label="Nome" /></FormSheet>);
    expect(field.closest("[inert]")).not.toBeNull();
    rerender(<FormSheet title="Contato" open onOpenChange={() => {}}><input aria-label="Nome" /></FormSheet>);
    expect(screen.getByLabelText("Nome").closest("[inert]")).toBeNull();
  });
});

describe("useLateFailure", () => {
  const sending = { fail: () => {} };
  function Sending({ name }: { name?: string }) {
    const saidLate = useLateFailure(undefined, name ? { name } : undefined);
    const [said, setSaid] = useState("");
    useEffect(() => {
      sending.fail = () => setSaid(saidLate(new Error("Falhou")) ? "only in the notice" : "in the form");
    });
    return (
      <>
        <p>{said}</p>
        {!name && <FormSheetFooter dirty={false} pending={false} />}
      </>
    );
  }
  function Page({ isLeft = false, isClosed = false }) {
    return (
      <>
        <Toaster />
        <Activity mode={isLeft ? "hidden" : "visible"}>
          <FormSheet title="Contato" open={!isClosed} onOpenChange={() => undefined}>
            <Sending />
          </FormSheet>
        </Activity>
      </>
    );
  }

  it("says nothing while the form is on screen", async () => {
    render(<Page />);
    act(() => sending.fail());
    expect(screen.getByText("in the form")).toBeInTheDocument();
    expect(screen.queryByText(/falhou depois/)).not.toBeInTheDocument();
  });

  it("still knows, on the page left behind, that the answer was lost", async () => {
    const { rerender } = render(<Page />);
    rerender(<Page isLeft />);
    act(() => sending.fail());
    expect(document.querySelector("[data-unconfirmed]")).toHaveAttribute(
      "data-unconfirmed",
      "O envio de “Contato” pode ter sido salvo. Confira antes de repetir.",
    );
  });

  it("says it on another page, and the form that was left keeps the failure", async () => {
    const { rerender } = render(<Page />);
    rerender(<Page isLeft />);
    act(() => sending.fail());
    expect(await screen.findByText("O envio de “Contato” pode ter sido salvo. Confira antes de repetir.")).toBeInTheDocument();
    rerender(<Page />);
    expect(await screen.findByText("in the form")).toBeInTheDocument();
  });

  it("is the only one to say it when the sheet was closed", async () => {
    const { rerender } = render(<Page />);
    rerender(<Page isClosed />);
    act(() => sending.fail());
    const notice = await screen.findByText("O envio de “Contato” pode ter sido salvo. Confira antes de repetir.");
    expect(screen.queryByText("in the form")).not.toBeInTheDocument();
    // It stays until the person closes it.
    expect(within(notice.closest("li")!).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  });

  it("takes the name of a form that is not in a sheet", async () => {
    const page = (mode: "visible" | "hidden") => (
      <>
        <Toaster />
        <Activity mode={mode}>
          <Sending name="Descrição" />
        </Activity>
      </>
    );
    const { rerender } = render(page("visible"));
    rerender(page("hidden"));
    act(() => sending.fail());
    expect(await screen.findByText("O envio de “Descrição” pode ter sido salvo. Confira antes de repetir.")).toBeInTheDocument();
  });

  it("does not say that the person left when the form went away with the page in sight", async () => {
    const page = (isGone: boolean) => (
      <>
        <Toaster />
        <FormSheet title="Contato" open onOpenChange={() => undefined}>
          {!isGone && <Sending />}
        </FormSheet>
      </>
    );
    const { rerender } = render(page(false));
    rerender(page(true));
    act(() => sending.fail());
    expect(await screen.findByText("O envio de “Contato” pode ter sido salvo. Confira antes de repetir.")).toBeInTheDocument();
  });

  describe("after a try without an answer", () => {
    const lost = () => new TypeError("Failed to fetch");
    const stale = () => new ApiError(new Response(null, { status: 409 }), { error: { code: "conflict", message: "Mudou." } });
    const mayBeSaved = "O envio de “Contato” pode ter sido salvo. Confira antes de repetir.";
    let saidLate: ReturnType<typeof useLateFailure>;
    function Edit({ recordId }: { recordId?: string }) {
      const late = useLateFailure(undefined, { recordId });
      useEffect(() => {
        saidLate = late;
      });
      return <FormSheetFooter dirty={false} pending={false} />;
    }
    const page = (isClosed: boolean, recordId?: string) => (
      <>
        <Toaster />
        <FormSheet title="Contato" open={!isClosed} onOpenChange={() => undefined}>
          <Edit recordId={recordId} />
        </FormSheet>
      </>
    );
    const fail = (error: Error) => act(() => void saidLate(error));

    it.each([
      ["is lost too", lost, "c1"],
      ["is refused", stale, "c1"],
      ["is refused, in a form that creates", stale, undefined],
    ])("says once that it may have been saved when the next %s, with the sheet closed", async (_, failure, recordId) => {
      const { rerender } = render(page(false, recordId));
      fail(lost());
      rerender(page(true, recordId));
      fail(failure());
      expect(await screen.findByText(mayBeSaved)).toBeInTheDocument();
      expect(screen.getAllByText(mayBeSaved)).toHaveLength(1);
      expect(screen.queryByText(changeNotSaved)).not.toBeInTheDocument();
    });

    const forbidden = () => new ApiError(new Response(null, { status: 403 }), { error: { code: "forbidden", message: "Não." } });
    const tooMany = () => new ApiError(new Response(null, { status: 429 }), { error: { code: "rate_limited", message: "Calma." } });
    it.each([
      ["for lack of permission", forbidden, "c1", /permissão/],
      ["for too many tries", tooMany, "c1", /tentativas/],
      ["for too many tries, in a form that creates", tooMany, undefined, /tentativas/],
    ])("says why the next is refused %s, and that the first may have been saved, with the sheet closed", async (_, failure, recordId, why) => {
      const { rerender } = render(page(false, recordId));
      fail(lost());
      rerender(page(true, recordId));
      fail(failure());
      expect(await screen.findByText(why)).toBeInTheDocument();
      expect(await screen.findByText(mayBeSaved)).toBeInTheDocument();
      expect(screen.queryByText(/falhou/)).not.toBeInTheDocument();
    });

    it("says only that the record is gone when it is", async () => {
      const { rerender } = render(page(false, "c1"));
      fail(lost());
      rerender(page(true, "c1"));
      fail(new ApiError(new Response(null, { status: 404 }), { error: { code: "not_found", message: "Não." } }));
      expect(await screen.findByText(/falhou/)).toBeInTheDocument();
      expect(screen.queryByText(mayBeSaved)).not.toBeInTheDocument();
    });

    it.each([
      ["is lost too", lost],
      ["is refused", stale],
    ])("leaves it to the form when the next %s, with the sheet open", async (_, failure) => {
      render(page(false, "c1"));
      fail(lost());
      fail(failure());
      expect(toast.getToasts()).toEqual([]);
    });

    it.each([
      ["it was saved", "c1", () => saidLate.answered()],
      ["the form went on to another record", "c2", () => {}],
    ])("says of a refusal that nothing was saved once %s", async (_, next, settle) => {
      const { rerender } = render(page(false, "c1"));
      fail(lost());
      act(settle);
      rerender(page(false, next));
      rerender(page(true, next));
      fail(stale());
      expect(await screen.findByText(changeNotSaved)).toBeInTheDocument();
      expect(screen.queryByText(mayBeSaved)).not.toBeInTheDocument();
    });
  });
});

describe("useAfterSuccess", () => {
  const saving = { finish: () => {} };
  const onShown = vi.fn();
  const onReturn = vi.fn();
  function Saving() {
    const afterSuccess = useAfterSuccess();
    useEffect(() => {
      saving.finish = () => afterSuccess(onShown, onReturn);
    });
    return null;
  }
  const page = ({ isLeft = false, isClosed = false, opening = 1 }) => (
    <Activity mode={isLeft ? "hidden" : "visible"}>
      <FormSheet title="Contato" open={!isClosed} onOpenChange={() => undefined}>
        <Saving key={opening} />
      </FormSheet>
    </Activity>
  );
  const wait = () => act(() => new Promise((resolve) => setTimeout(resolve, 20)));
  beforeEach(() => {
    onShown.mockClear();
    onReturn.mockClear();
  });

  it("goes on when the form is on screen", () => {
    render(page({}));
    act(() => saving.finish());
    expect(onShown).toHaveBeenCalledOnce();
    expect(onReturn).not.toHaveBeenCalled();
  });

  it("waits on a page left behind, and ends once when it is shown again", async () => {
    const { rerender } = render(page({}));
    rerender(page({ isLeft: true }));
    act(() => saving.finish());
    await wait();
    expect(onReturn).not.toHaveBeenCalled();
    rerender(page({}));
    await wait();
    rerender(page({ isLeft: true }));
    rerender(page({}));
    await wait();
    expect(onReturn).toHaveBeenCalledOnce();
    expect(onShown).not.toHaveBeenCalled();
  });

  it("does not close the sheet that starts over on the way back", async () => {
    const { rerender } = render(page({}));
    rerender(page({ isLeft: true }));
    act(() => saving.finish());
    rerender(page({ opening: 2 }));
    await wait();
    expect(onReturn).not.toHaveBeenCalled();
  });

  it("does nothing for a sheet that was closed, or a form that another one replaced", async () => {
    const { rerender } = render(page({}));
    const { finish } = saving;
    rerender(page({ opening: 2 }));
    act(() => finish());
    rerender(page({ opening: 2, isClosed: true }));
    act(() => saving.finish());
    await wait();
    expect(onShown).not.toHaveBeenCalled();
    expect(onReturn).not.toHaveBeenCalled();
  });

  describe("in a sheet that is in the address", () => {
    const onOpenChange = vi.fn();
    const inAddress = (isLeft = false) => (
      <Activity mode={isLeft ? "hidden" : "visible"}>
        <FormSheet title="Contato" open onOpenChange={onOpenChange}>
          <NameForm onDone={() => undefined} />
          <Saving />
        </FormSheet>
      </Activity>
    );
    beforeEach(() => {
      onOpenChange.mockClear();
      window.history.replaceState(null, "", "/clientes?novo=1");
      return () => window.history.replaceState(null, "", "/");
    });

    async function saveWithThePageLeft(isAsking = false) {
      const { rerender } = render(inAddress());
      await wait();
      await userEvent.type(screen.getByLabelText("Nome"), "Ana");
      if (isAsking) {
        await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
        await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
      } else await userEvent.tab();
      rerender(inAddress(true));
      act(() => saving.finish());
      return () => rerender(inAddress());
    }

    it("starts over empty when a link asks for it", async () => {
      const comeBack = await saveWithThePageLeft();
      comeBack();
      await wait();
      expect(screen.getByLabelText("Nome")).toHaveValue("");
      expect(onReturn).not.toHaveBeenCalled();
    });

    it("ends when the button of the browser brings the page back", async () => {
      const comeBack = await saveWithThePageLeft();
      window.dispatchEvent(new PopStateEvent("popstate"));
      comeBack();
      await wait();
      expect(onReturn).toHaveBeenCalledOnce();
    });

    it("does not keep the question about discarding what was saved", async () => {
      const comeBack = await saveWithThePageLeft(true);
      comeBack();
      await wait();
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      expect(screen.getByLabelText("Nome")).toHaveValue("");
      expect(onOpenChange).not.toHaveBeenCalled();
    });
  });
});
