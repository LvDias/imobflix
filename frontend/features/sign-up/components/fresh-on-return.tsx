"use client";

import { Fragment, useLayoutEffect, useState } from "react";

export function FreshOnReturn({ children }: { children: React.ReactNode }) {
  const [visit, setVisit] = useState(0);
  useLayoutEffect(() => () => setVisit((current) => current + 1), []);
  return <Fragment key={visit}>{children}</Fragment>;
}
