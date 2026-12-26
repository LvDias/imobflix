import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";
import { cn } from "cn";

type Folded = {
  title: string;
  // What is inside, said while it is closed. Never the name of a customer.
  summary: string;
  ref?: React.Ref<HTMLHeadingElement>;
  children: React.ReactNode;
};

// Starts closed, and what is inside is only there while it is open: a list reads nothing before that.
export function ClosedSection({ children, ...props }: Folded) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <FoldedSection {...props} isOpen={isOpen} onToggle={setIsOpen}>
      {isOpen && children}
    </FoldedSection>
  );
}

// A section that is one line until it is opened: what is over, or what is seldom needed.
export function FoldedSection({
  title,
  summary,
  isOpen,
  onToggle,
  ref,
  children,
}: Folded & { isOpen: boolean; onToggle: (isOpen: boolean) => void }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-3 border-t pt-2">
      <div className="relative flex min-h-11 items-start gap-2 py-2">
        <div className="min-w-0 flex-1 wrap-anywhere">
          {/* Whoever is sent to the title finds it open. */}
          <h2 id={id} ref={ref} tabIndex={-1} className="scroll-mt-24 text-lg font-semibold" onFocus={() => onToggle(true)}>
            {title}
          </h2>
          <p id={`${id}-summary`} className="text-sm text-muted-foreground tabular-nums">
            {!isOpen && summary}
          </p>
        </div>
        {/* Beside the title, and not inside it: Safari gives the focus of a press to the title around the button, which would
            open it just before the press closed it. */}
        <button
          type="button"
          aria-expanded={isOpen}
          aria-controls={`${id}-content`}
          aria-labelledby={`${id} ${id}-summary`}
          onClick={() => onToggle(!isOpen)}
          className="-my-2 flex size-11 shrink-0 items-center justify-end outline-none after:absolute after:inset-0 focus-visible:after:rounded-md focus-visible:after:ring-2 focus-visible:after:ring-ring"
        >
          <ChevronDown className={cn("size-5 text-muted-foreground", isOpen && "rotate-180")} aria-hidden />
        </button>
      </div>
      <div id={`${id}-content`} hidden={!isOpen} className="space-y-3">
        {children}
      </div>
    </section>
  );
}
