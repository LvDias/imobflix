"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname } from "next/navigation";
import { Component, useEffect, useEffectEvent, useRef, useState } from "react";
import { letBrowserGo } from "@/components/shared/hold-browser";
import { showNotice } from "@/components/shared/lasting-notice";
import { useUnsavedText } from "@/components/shared/use-unsaved-text";
import { replaceDocument } from "@/lib/session";
import { forgetRefused } from "@/features/customers/shared/api/forget-refused";
import { dropPersonalData, lostInSheets, mustReload, onErasure, rememberShown, replaceWithoutAsking, sayingSheetsAreLost, type Erasure, type ErasureNotice, type LostInSheets } from "@/features/customers/shared/api/erasure";

const reopen = (notice?: ErasureNotice) => replaceDocument(window.location.pathname + window.location.search, notice);

// The pages go in the same commit that leaves them, and only a class can read the document before that.
class Pages extends Component<{ leaving: boolean; onLeave: (lost: LostInSheets) => void; children: React.ReactNode }> {
  getSnapshotBeforeUpdate(before: { leaving: boolean }) {
    return this.props.leaving && !before.leaving ? lostInSheets() : null;
  }
  componentDidUpdate(_props: unknown, _state: unknown, lost: LostInSheets | null) {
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

  const forget = useEffectEvent((erasure: Erasure, notice?: ErasureNotice, sender?: Element | null) => {
    // After a merge, a hidden page may show who is erased now under the id of the discarded record.
    if (erasure.reason === "merged") hidesMerged.current ||= shown.has(erasure.id);
    const mayHideMerged = hidesMerged.current && !["merged", "departed"].includes(erasure.reason);
    if (mayHideMerged || mustReload(queryClient, shown, erasure)) {
      if (erasure.reason === "merged") return reopen(sayingSheetsAreLost(notice));
      // Each customer who leaves comes by itself, and after the first the browser is no longer held.
      lostText.current ||= hasUnsavedText() || lostInSheets(sender) !== "nothing";
      replaceWithoutAsking(window.location.pathname + window.location.search, notice, lostText.current);
      return;
    }
    dropPersonalData(queryClient, erasure.reason);
    setStaleOn(pathname);
    if (notice) said.current = { notice, isShown: showNotice(notice) };
  });
  useEffect(() => rememberShown(queryClient, shown), [queryClient, shown]);
  useEffect(() => forgetRefused(queryClient), [queryClient]);
  useEffect(() => onErasure((erasure, notice, sender) => forget(erasure, notice, sender)), []);
  const leave = (lost: LostInSheets) => {
    // The guard of the page that just went is still there, and who stayed would have nothing on the screen.
    letBrowserGo();
    reopen(sayingSheetsAreLost(said.current?.isShown() ? said.current.notice : undefined, lost));
  };

  return (
    <Pages leaving={leaving} onLeave={leave}>
      {children}
    </Pages>
  );
}
