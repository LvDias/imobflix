import { useEffect, useRef } from "react";
import { propertyUseLabels } from "../schemas/deal";

export type Change = { label: string; old: string; next: string };

export const quoted = (text: string | null | undefined) => (text ? `“${text}”` : "não informado");
export const useText = (use: keyof typeof propertyUseLabels | null | undefined) =>
  use ? propertyUseLabels[use] : "não informado";

export function WhatChanges({
  changes,
  value,
  takesFocus = false,
  children,
}: {
  changes: Change[];
  // About the value of the deal, when there is something to say.
  value?: string;
  takesFocus?: boolean;
  children?: React.ReactNode;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (takesFocus) headingRef.current?.focus();
  }, [takesFocus]);
  const shown = changes.filter(({ old, next }) => old !== next);
  return (
    <section aria-labelledby="o-que-muda" className="space-y-2 text-sm">
      <h3 id="o-que-muda" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        O que muda no negócio
      </h3>
      {shown.map(({ label, old, next }) => (
        <p key={label} className="wrap-anywhere">
          {label}: <span className="sr-only">de </span>
          {old} <span aria-hidden>→</span>{" "}
          <span className="sr-only">para</span> {next}
        </p>
      ))}
      {value && <p className="tabular-nums">{value}</p>}
      {shown.length === 0 && !value && <p>Os dados do negócio já são estes.</p>}
      {children}
    </section>
  );
}
