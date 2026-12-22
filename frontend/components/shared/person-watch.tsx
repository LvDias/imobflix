"use client";

import { useEffect, useState } from "react";
import { onPersonChange } from "@/lib/api/send";
import { replaceDocument } from "@/lib/session";

export function PersonWatch({ children }: { children: React.ReactNode }) {
  const [changed, setChanged] = useState(false);
  useEffect(() => onPersonChange(() => setChanged(true)), []);
  useEffect(() => {
    if (changed) replaceDocument("/");
  }, [changed]);
  return changed ? null : children;
}
