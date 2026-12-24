import { render } from "@testing-library/react";
import { Toaster } from "sonner";
import { describe, expect, it, vi } from "vitest";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { rememberOwnParticipants, useLostParticipants } from "./use-lost-participants";

const party = (id: string) => ({ contact_id: id, name: `Pessoa ${id}`, role: "buyer" as const, is_main: false });
const both = [party("a"), party("b")];

function Watch({ id, parties, readAt, onLost }: { id: string; parties: typeof both; readAt: number; onLost: () => boolean }) {
  useLostParticipants({ id, parties }, readAt, onLost);
  return null;
}

function show(id: string) {
  const onLost = vi.fn(() => true);
  const page = (parties: typeof both, readAt: number) => (
    <PageLeftBehind>
      <Watch id={id} parties={parties} readAt={readAt} onLost={onLost} />
      <Toaster />
    </PageLeftBehind>
  );
  const { rerender } = render(page(both, Date.now()));
  return { onLost, read: (parties: typeof both) => rerender(page(parties, Date.now() + 1)) };
}

describe("useLostParticipants", () => {
  it("closes on the first reading after coming back", async () => {
    const { onLost, read } = show("one");
    await hidePage(true);
    await hidePage(false);
    expect(onLost).not.toHaveBeenCalled();
    read([party("a")]);
    expect(onLost).toHaveBeenCalledTimes(1);
  });

  it("does not close for a reading with the page in sight", async () => {
    const { onLost, read } = show("two");
    read([party("a")]);
    await hidePage(true);
    await hidePage(false);
    read([party("a")]);
    read([]);
    expect(onLost).not.toHaveBeenCalled();
  });

  it("does not close for a change made here", async () => {
    const { onLost, read } = show("three");
    await hidePage(true);
    await hidePage(false);
    rememberOwnParticipants("three");
    read([party("a")]);
    expect(onLost).not.toHaveBeenCalled();
  });

  it("compares with what was there before the first of two exits", async () => {
    const { onLost, read } = show("four");
    await hidePage(true);
    await hidePage(false);
    await hidePage(true);
    await hidePage(false);
    read([party("b")]);
    expect(onLost).toHaveBeenCalledTimes(1);
  });
});
