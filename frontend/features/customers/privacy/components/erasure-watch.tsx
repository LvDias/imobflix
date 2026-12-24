"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname } from "next/navigation";
import { Component, useEffect, useEffectEvent, useRef, useState } from "react";
import { showNotice } from "@/components/shared/lasting-notice";
import { useUnsavedText } from "@/components/shared/use-unsaved-text";
import { replaceDocument } from "@/lib/session";
import { forgetRefused } from "@/features/customers/shared/api/forget-refused";
import { dropPersonalData, mustReload, onErasure, rememberShown, replaceWithoutAsking, sayingTextIsLost, type Erasure, type ErasureNotice } from "@/features/customers/shared/api/erasure";
import { textLost } from "@/features/customers/shared/api/use-lost-participants";

const reopen = (notice?: ErasureNotice) => replaceDocument(window.location.pathname + window.location.search, notice);

type Lost = "nothing" | "typed" | "sending";

// In the sheets of every page, also of those that Next keeps hidden. One that is closing has nothing to lose.
function lostInSheets(): Lost {
  const typed = [...document.querySelectorAll("[data-dirty]")].filter((node) => !node.closest("[data-state=closed]"));
  if (typed.length === 0) return "nothing";
  return typed.some((node) => node.matches("[data-pending]")) ? "sending" : "typed";
}

// The pages go in the same commit that leaves them, and only a class can read the document before that.
class Pages extends Component<{ leaving: boolean; onLeave: (lost: Lost) => void; children: React.ReactNode }> {
  getSnapshotBeforeUpdate(before: { leaving: boolean }) {
    return this.props.leaving && !before.leaving ? lostInSheets() : null;
  }
  componentDidUpdate(_props: unknown, _state: unknown, lost: Lost | null) {
    if (lost) this.props.onLeave(lost);
  }
  render() {
    return this.props.leaving ? null : this.props.children;
  }
}

export function ErasureWatch({ children }: { children: React.ReactNode }) {
  const queryClient = useQueryClient();
  const pathname = usePathname();
  const [shown] = useState(() => new Set<string>());
  const [staleOn, setStaleOn] = useState<string>();
  const hasUnsavedText = useUnsavedText();
  const lostText = useRef(false);
  const hidesMerged = useRef(false);
  // The new document would take away a notice that the person is still reading.
  const said = useRef<{ notice: ErasureNotice; isShown: () => boolean }>(undefined);
  const leaving = staleOn !== undefined && staleOn !== pathname;

  const forget = useEffectEvent((erasure: Erasure, notice?: ErasureNotice) => {
    // After a merge, a hidden page may show who is erased now under the id of the discarded record.
    if (erasure.reason === "merged") hidesMerged.current ||= shown.has(erasure.id);
    const mayHideMerged = hidesMerged.current && !["merged", "departed"].includes(erasure.reason);
    if (mayHideMerged || mustReload(queryClient, shown, erasure)) {
      if (erasure.reason === "merged") return reopen(notice);
      // Each customer who leaves comes by itself, and after the first the browser is no longer held.
      lostText.current ||= hasUnsavedText() || document.querySelector("[data-dirty]") !== null;
      replaceWithoutAsking(window.location.pathname + window.location.search, notice, lostText.current);
      return;
    }
    dropPersonalData(queryClient, erasure.reason);
    setStaleOn(pathname);
    if (notice) said.current = { notice, isShown: showNotice(notice) };
  });
  useEffect(() => rememberShown(queryClient, shown), [queryClient, shown]);
  useEffect(() => forgetRefused(queryClient), [queryClient]);
  useEffect(() => onErasure((erasure, notice) => forget(erasure, notice)), []);
  const leave = (lost: Lost) => {
    const notice = said.current?.isShown() ? said.current.notice : undefined;
    if (lost === "nothing") return reopen(notice);
    // Nobody knows whether what was on its way arrived.
    reopen(sayingTextIsLost(notice, lost === "typed" ? textLost : undefined));
  };

  return (
    <Pages leaving={leaving} onLeave={leave}>
      {children}
    </Pages>
  );
}
