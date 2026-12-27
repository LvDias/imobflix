"use client";

import { ChevronDown } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState } from "react";
import { useFormContext, useFormState, useWatch, type FieldValues } from "react-hook-form";
import { Button } from "@/components/ui/button";

type Summary<Values> = (values: Values) => string;

// Fields of a form behind one row, which says what they have. Opens by itself, with the focus, when one of them is refused.
export function ClosedGroup<Values extends FieldValues>({
  title,
  optional = false,
  startsOpen = false,
  names,
  summary,
  children,
}: {
  title: string;
  optional?: boolean;
  // For what is already filled when the form opens.
  startsOpen?: boolean;
  names: readonly (keyof Values & string)[];
  summary: Summary<Values>;
  children: React.ReactNode;
}) {
  const id = useId();
  const boxRef = useRef<HTMLElement>(null);
  const { errors } = useFormState();
  const [isOpen, setIsOpen] = useState(startsOpen);
  const isRefused = names.some((name) => errors[name]);
  if (isRefused && !isOpen) setIsOpen(true);

  useLayoutEffect(() => {
    if (!isRefused) return;
    const invalid = '[aria-invalid="true"], [data-problem]';
    // Another refused field that was already on the screen keeps the focus.
    if (document.activeElement?.closest(invalid)) return;
    boxRef.current?.querySelector<HTMLElement>(invalid)?.focus();
  }, [isRefused]);

  return (
    <section ref={boxRef} className="space-y-4 border-t pt-4 first-of-type:border-t-0 first-of-type:pt-0">
      <div>
        <h3 className="text-base font-semibold">
          <Button
            variant="ghost"
            type="button"
            className="h-auto min-h-11 w-full justify-between px-0 text-left text-base font-semibold whitespace-normal hover:bg-transparent"
            aria-expanded={isOpen}
            aria-describedby={isOpen ? undefined : id}
            onClick={() => setIsOpen(!isOpen)}
          >
            {title}
            {optional && " (opcional)"}
            <ChevronDown aria-hidden className={isOpen ? "rotate-180" : undefined} />
          </Button>
        </h3>
        {!isOpen && <SummaryText id={id} of={summary} />}
      </div>
      <div data-kept-hidden hidden={!isOpen} className="space-y-4">
        {children}
      </div>
    </section>
  );
}

function SummaryText<Values extends FieldValues>({ id, of }: { id: string; of: Summary<Values> }) {
  const { control, getValues } = useFormContext<Values>();
  useWatch({ control });
  return (
    <p id={id} className="text-sm wrap-anywhere text-muted-foreground">
      {of(getValues())}
    </p>
  );
}
