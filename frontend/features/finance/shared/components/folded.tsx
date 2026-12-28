import { useEffect, useId, useImperativeHandle, useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import { flushSync } from "react-dom";
import { useFormState, type FieldPath, type FieldValues, type UseFormReturn } from "react-hook-form";
import { cn } from "cn";
import { Button } from "@/components/ui/button";

export type FoldedHandle = { open: () => void };

// One button that says what is already filled, over the fields. An error in one of them opens it.
export function Folded<Input extends FieldValues, Output>({
  form,
  names,
  alwaysOpen = false,
  startsOpen = alwaysOpen,
  label,
  ref,
  children,
}: {
  form: UseFormReturn<Input, unknown, Output>;
  names: readonly FieldPath<Input>[];
  alwaysOpen?: boolean;
  startsOpen?: boolean;
  label: (open: boolean) => React.ReactNode;
  ref?: React.Ref<FoldedHandle>;
  children: React.ReactNode;
}) {
  const id = useId();
  const [open, setOpen] = useState(startsOpen);
  const contentRef = useRef<HTMLDivElement>(null);
  // At once: whoever opens it from outside moves the focus into it next.
  useImperativeHandle(ref, () => ({ open: () => flushSync(() => setOpen(true)) }), []);
  const formState = useFormState({ control: form.control });
  const hasError = names.some((name) => form.getFieldState(name, formState).error);
  if (hasError && !open) setOpen(true);

  useEffect(() => {
    if (!hasError || document.activeElement?.matches("[aria-invalid=true]")) return;
    contentRef.current?.querySelector<HTMLElement>("[aria-invalid=true]")?.focus();
  }, [hasError]);

  return (
    <div className="space-y-6">
      {!alwaysOpen && (
        <Button
          type="button"
          variant="outline"
          // The gray text of the label has too little contrast over the /50 of the outline button in the dark.
          className="h-auto min-h-11 w-full justify-between gap-3 py-2 text-left font-normal whitespace-normal dark:hover:bg-input/40"
          aria-expanded={open}
          aria-controls={id}
          onClick={() => setOpen(!open)}
        >
          {label(open)}
          <ChevronDown className={cn("shrink-0", open && "rotate-180")} aria-hidden />
        </Button>
      )}
      <div id={id} ref={contentRef} data-kept-hidden hidden={!open} className="space-y-6">
        {children}
      </div>
    </div>
  );
}
