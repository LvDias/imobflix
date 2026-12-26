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
      {/* Whoever is sent to the title finds it open. */}
      <h2
        ref={ref}
        tabIndex={-1}
        className="scroll-mt-24"
        onFocus={({ target, currentTarget }) => {
          if (target === currentTarget) onToggle(true);
        }}
      >
        <button
          type="button"
          aria-expanded={isOpen}
          aria-controls={`${id}-content`}
          onClick={() => onToggle(!isOpen)}
          className="flex min-h-11 w-full items-start gap-2 rounded-md py-2 text-left outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
        >
          <span className="min-w-0 flex-1 wrap-anywhere">
            <span id={id} className="text-lg font-semibold">
              {title}
            </span>
            {!isOpen && (
              <>
                {" "}
                <span className="block text-sm font-normal text-muted-foreground tabular-nums">{summary}</span>
              </>
            )}
          </span>
          <ChevronDown className={cn("mt-1 size-5 shrink-0 text-muted-foreground", isOpen && "rotate-180")} aria-hidden />
        </button>
      </h2>
      <div id={`${id}-content`} hidden={!isOpen} className="space-y-3">
        {children}
      </div>
    </section>
  );
}
