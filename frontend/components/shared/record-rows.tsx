"use client";

import { ChevronDown, TriangleAlert } from "lucide-react";
import { createContext, useContext, useEffect, useEffectEvent, useId, useLayoutEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { cn } from "cn";

// The same words in every row with nothing in it.
export const nothingYet = "Nada ainda";

type Note = { text: string; isWarning: boolean | "first" };
type Rows = { isOpen: (id: string) => boolean; toggle: (id: string, open: boolean) => void };

const RowsContext = createContext<Rows | null>(null);
const NoteContext = createContext<((key: string, note: Note | null) => void) | null>(null);

// Inside it, every RecordSection is a closed row that says what it has. Closed, its content is only hidden: what is
// being sent, read or typed there goes on.
export function RecordRows({ children }: { children: React.ReactNode }) {
  const [opensAll, setOpensAll] = useState(false);
  const [changed, setChanged] = useState<ReadonlySet<string>>(new Set());
  const listRef = useRef<HTMLDivElement>(null);

  // The address leads to a block, also when the person comes back to this page by it.
  useEffect(() => {
    const wanted = window.location.hash.slice(1);
    if (!wanted) return;
    [...(listRef.current?.querySelectorAll<HTMLElement>("h2[id]") ?? [])].find(({ id }) => id === wanted)?.focus();
  }, []);

  const rows: Rows = {
    isOpen: (id) => changed.has(id) !== opensAll,
    toggle: (id, open) =>
      setChanged((before) => {
        const after = new Set(before);
        if (open === opensAll) after.delete(id);
        else after.add(id);
        return after;
      }),
  };

  return (
    <div ref={listRef} className="space-y-6">
      <div className="flex justify-end">
        <Button
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => {
            setOpensAll(!opensAll);
            setChanged(new Set());
          }}
        >
          {opensAll ? "Fechar tudo" : "Abrir tudo"}
        </Button>
      </div>
      <RowsContext value={rows}>{children}</RowsContext>
    </div>
  );
}

export function RowGroup({ title, children }: { title: string; children: React.ReactNode }) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} className="space-y-2">
      <p id={id} className="text-sm font-semibold text-muted-foreground">
        {title}
      </p>
      <div className="overflow-hidden rounded-xl border bg-card">{children}</div>
    </div>
  );
}

export const useRows = () => useContext(RowsContext);

// What the row of this content says while closed. A warning comes first, and is for what must not be missed there.
// With `"first"` it also comes before the other warnings, whichever of them is read before: money that is late.
export function useRowNote(text: string | false | null | undefined, isWarning: Note["isWarning"] = false) {
  const key = useId();
  const say = useContext(NoteContext);
  useLayoutEffect(() => {
    if (!say || !text) return;
    say(key, { text, isWarning });
    return () => say(key, null);
  }, [isWarning, key, say, text]);
}

export function RecordRow({
  id,
  title,
  headingRef,
  summary,
  opensFor,
  children,
}: {
  id: string;
  title: string;
  headingRef?: React.Ref<HTMLHeadingElement>;
  summary?: string;
  opensFor?: string | null;
  children: React.ReactNode;
}) {
  const ownId = useId();
  const rows = useContext(RowsContext)!;
  const [notes, setNotes] = useState<Record<string, Note | null>>({});
  const [say] = useState(() => (key: string, note: Note | null) => setNotes((all) => ({ ...all, [key]: note })));
  const isOpen = rows.isOpen(id);
  const { toggle } = rows;

  // Before what is inside takes the focus by the same address.
  const open = useEffectEvent(() => toggle(id, true));
  useLayoutEffect(() => {
    if (opensFor) open();
  }, [opensFor]);

  const said = Object.values(notes).filter((note) => note !== null);
  const textOf = (...kinds: Note["isWarning"][]) => [
    ...new Set(kinds.flatMap((kind) => said.filter(({ isWarning }) => isWarning === kind).map(({ text }) => text))),
  ];
  const warnings = textOf("first", true);
  const texts = [summary, ...textOf(false)].filter(Boolean);

  return (
    <section aria-labelledby={id} className="border-b last:border-b-0">
      <div className="relative flex min-h-14 items-center gap-3 px-4 py-2 hover:bg-muted/50">
        <div className="flex min-w-0 flex-1 flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5">
          {/* Whoever is sent to this block, by a button, an address or what is missing, finds it open. */}
          <h2
            id={id}
            ref={headingRef}
            tabIndex={-1}
            className="scroll-mt-24 text-base font-semibold wrap-anywhere"
            onFocus={() => toggle(id, true)}
          >
            {title}
          </h2>
          {/* Open, the content says it. */}
          <p id={`${ownId}-summary`} className="min-w-0 text-sm text-muted-foreground tabular-nums wrap-anywhere">
            {!isOpen && warnings.length > 0 && (
              <span className="font-medium text-foreground">
                <TriangleAlert className="mr-1 inline size-4 align-text-bottom" aria-hidden />
                {warnings.join(" · ")}
              </span>
            )}
            {!isOpen && warnings.length > 0 && texts.length > 0 && " · "}
            {!isOpen && texts.join(" · ")}
          </p>
        </div>
        {/* Beside the title, and not around it: the title takes the focus alone. */}
        <button
          type="button"
          aria-expanded={isOpen}
          aria-controls={`${ownId}-content`}
          aria-labelledby={`${id} ${ownId}-summary`}
          className="-mr-3 flex size-11 shrink-0 items-center justify-center outline-none after:absolute after:inset-0 focus-visible:after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
          onClick={() => toggle(id, !isOpen)}
        >
          <ChevronDown className={cn("size-5 text-muted-foreground", isOpen && "rotate-180")} aria-hidden />
        </button>
      </div>
      <NoteContext value={say}>
        <div id={`${ownId}-content`} hidden={!isOpen} className="space-y-4 px-4 pt-2 pb-4">
          {children}
        </div>
      </NoteContext>
    </section>
  );
}
