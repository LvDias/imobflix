"use client";

import Link from "next/link";
import { profilePath, type Step } from "./steps";

export type OpenStep = (step: Step, field?: string) => void;

export function StepLink({
  step,
  field,
  onOpen,
  ...props
}: Omit<React.ComponentProps<typeof Link>, "href"> & { step: Step; field?: string; onOpen: OpenStep }) {
  return (
    <Link
      {...props}
      href={`${profilePath}?etapa=${step.slug}`}
      prefetch={false}
      onNavigate={(event) => {
        event.preventDefault();
        onOpen(step, field);
      }}
    />
  );
}
