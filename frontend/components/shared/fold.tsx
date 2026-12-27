"use client";

import { ChevronDown } from "lucide-react";
import { useId } from "react";
import { cn } from "cn";

// One line that opens what explains the values around it. An amount that asks for something never goes inside.
export function Fold({
  title,
  about,
  summary,
  isOpen,
  onToggle,
  ref,
  children,
}: {
  title: string;
  // Only for who hears it, when there is more than one with the same title.
  about?: string;
  // What is inside, said while it is closed. Never the name of a customer, an owner or a tenant.
  summary: string;
  isOpen: boolean;
  onToggle: () => void;
  ref?: React.Ref<HTMLButtonElement>;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <div className="border-t">
      <button
        ref={ref}
        type="button"
        aria-expanded={isOpen}
        aria-controls={id}
        onClick={onToggle}
        className="flex min-h-11 w-full items-start gap-2 rounded-md py-3 text-left text-sm outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
      >
        <span className="min-w-0 flex-1 wrap-anywhere">
          <span className="font-semibold">{title}</span>{" "}
          {about && <span className="sr-only">{about}</span>}
          {/* The spaces are outside: at the edge of a block they would leave the name of the button. */}
          {!isOpen && (
            <>
              {" "}
              <span className="block text-muted-foreground tabular-nums">{summary}</span>
            </>
          )}
        </span>
        <ChevronDown className={cn("mt-0.5 size-4 shrink-0", isOpen && "rotate-180")} aria-hidden />
      </button>
      {/* Only hidden: what is on its way inside is not lost. */}
      <div id={id} hidden={!isOpen} className="space-y-4 pt-1 pb-3">
        {children}
      </div>
    </div>
  );
}
