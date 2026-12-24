"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname } from "next/navigation";
import { useEffect, useEffectEvent, useState } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { replaceDocument } from "@/lib/session";
import { dropPersonalData, mustReload, onErasure, rememberShown, type Erasure, type ErasureNotice } from "@/features/customers/shared/api/erasure";

const reopen = (notice?: ErasureNotice) => replaceDocument(window.location.pathname + window.location.search, notice);

export function ErasureWatch({ children }: { children: React.ReactNode }) {
  const queryClient = useQueryClient();
  const pathname = usePathname();
  const [shown] = useState(() => new Set<string>());
  const [staleOn, setStaleOn] = useState<string>();
  const leaving = staleOn !== undefined && staleOn !== pathname;

  const forget = useEffectEvent((erasure: Erasure, notice?: ErasureNotice) => {
    // After a merge, a hidden page may show who is erased now under the id of the discarded record.
    const hasForgotten = staleOn !== undefined && erasure.reason !== "merged";
    if (hasForgotten || mustReload(queryClient, shown, erasure)) {
      reopen(notice);
      return;
    }
    dropPersonalData(queryClient, erasure.reason);
    setStaleOn(pathname);
    if (typeof notice === "string") toast.success(notice);
    else if (notice) toast.warning(notice.warning, lastingNotice);
  });
  useEffect(() => rememberShown(queryClient, shown), [queryClient, shown]);
  useEffect(() => onErasure((erasure, notice) => forget(erasure, notice)), []);
  useEffect(() => {
    if (leaving) reopen();
  }, [leaving]);

  return leaving ? null : children;
}
