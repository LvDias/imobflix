"use client";

import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";
import { cn } from "cn";

type Folded = {
  id?: string;
  title: string;
  // What is inside, said while it is closed. Never what would identify somebody.
  summary?: React.ReactNode;
  // It has to stay open: its button does nothing, and says so.
  isHeld?: boolean;
  className?: string;
  ref?: React.Ref<HTMLHeadingElement>;
  children: React.ReactNode;
};

// Starts closed, and what is inside is only there while it is open: closing it forgets what was typed.
// `isHeld` opens it too, and `isBusy` only keeps it as it is. A new `opensFor`, something of the address, opens it. After any
// of them, only the person closes it: an answer or a question inside it would be lost.
export function ClosedSection({
  isHeld = false,
  isBusy = false,
  opensFor = null,
  children,
  ...props
}: Folded & { isBusy?: boolean; opensFor?: string | number | null }) {
  const [wasOpened, setWasOpened] = useState(false);
  const [openedFor, setOpenedFor] = useState<typeof opensFor>(null);
  if (opensFor !== openedFor) {
    setOpenedFor(opensFor);
    if (opensFor !== null) setWasOpened(true);
  }
  if (isHeld && !wasOpened) setWasOpened(true);
  const isOpen = isHeld || wasOpened;

  return (
    <FoldedSection {...props} isOpen={isOpen} isHeld={isHeld || (isOpen && isBusy)} onToggle={setWasOpened}>
      {isOpen && children}
    </FoldedSection>
  );
}

// A section that is one line until it is opened. By itself it only hides what is inside.
export function FoldedSection({
  id,
  title,
  summary,
  isOpen,
  isHeld = false,
  onToggle,
  className,
  ref,
  children,
}: Folded & { isOpen: boolean; onToggle: (isOpen: boolean) => void }) {
  const ownId = useId();
  const titleId = id ?? ownId;
  return (
    <section aria-labelledby={titleId} className={cn("space-y-3 border-t pt-2", className)}>
      <div className="relative flex min-h-11 items-start gap-2 py-2">
        <div className="min-w-0 flex-1 wrap-anywhere">
          {/* Whoever is sent to the title finds it open. */}
          <h2
            id={titleId}
            ref={ref}
            tabIndex={-1}
            className="scroll-mt-24 text-lg font-semibold"
            onFocus={() => onToggle(true)}
          >
            {title}
          </h2>
          <p id={`${ownId}-summary`} className="text-sm text-muted-foreground tabular-nums">
            {!isOpen && summary}
          </p>
        </div>
        {/* Beside the title, and not inside it: Safari gives the focus of a press to the title around the button, which would
            open it just before the press closed it. */}
        <button
          type="button"
          aria-expanded={isOpen}
          aria-disabled={isHeld}
          aria-controls={`${ownId}-content`}
          aria-labelledby={`${titleId} ${ownId}-summary`}
          onClick={() => {
            if (!isHeld) onToggle(!isOpen);
          }}
          className="-my-2 flex size-11 shrink-0 items-center justify-end outline-none after:absolute after:inset-0 focus-visible:after:rounded-md focus-visible:after:ring-2 focus-visible:after:ring-ring aria-disabled:opacity-50"
        >
          <ChevronDown className={cn("size-5 text-muted-foreground", isOpen && "rotate-180")} aria-hidden />
        </button>
      </div>
      <div id={`${ownId}-content`} hidden={!isOpen} className="space-y-3">
        {children}
      </div>
    </section>
  );
}
