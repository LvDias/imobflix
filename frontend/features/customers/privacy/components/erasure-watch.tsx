"use client";

import { useQueryClient } from "@tanstack/react-query";
import { usePathname } from "next/navigation";
import { useEffect, useEffectEvent, useState } from "react";
import { toast } from "sonner";
import { replaceDocument } from "@/lib/session";
import { dropPersonalData, isShowing, onErasure, type ErasureNotice } from "../api/erasure";

const reopen = (notice?: ErasureNotice) => replaceDocument(window.location.pathname + window.location.search, notice);

export function ErasureWatch({ children }: { children: React.ReactNode }) {
  const queryClient = useQueryClient();
  const pathname = usePathname();
  const [staleOn, setStaleOn] = useState<string>();
  const leaving = staleOn !== undefined && staleOn !== pathname;

  const forget = useEffectEvent((ids: string[], notice?: ErasureNotice) => {
    if (isShowing(queryClient, ids)) {
      reopen(notice);
      return;
    }
    dropPersonalData(queryClient);
    setStaleOn(pathname);
    if (typeof notice === "string") toast.success(notice);
    else if (notice) toast.warning(notice.warning);
  });
  useEffect(() => onErasure((ids, notice) => forget(ids, notice)), []);
  useEffect(() => {
    if (leaving) reopen();
  }, [leaving]);

  return leaving ? null : children;
}
