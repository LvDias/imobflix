"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname } from "next/navigation";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { showNotice } from "@/components/shared/lasting-notice";
import { useUnsavedText } from "@/components/shared/use-unsaved-text";
import { replaceDocument } from "@/lib/session";
import { forgetRefused } from "@/features/customers/shared/api/forget-refused";
import { dropPersonalData, mustReload, onErasure, rememberShown, replaceWithoutAsking, type Erasure, type ErasureNotice } from "@/features/customers/shared/api/erasure";

const reopen = (notice?: ErasureNotice) => replaceDocument(window.location.pathname + window.location.search, notice);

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
  useEffect(() => {
    if (leaving) reopen(said.current?.isShown() ? said.current.notice : undefined);
  }, [leaving]);

  return leaving ? null : children;
}
