import { CircleAlert, type LucideIcon } from "lucide-react";
import { useId } from "react";
import { FieldError, FieldLegend } from "@/components/ui/field";

type Option = { value: string; label: string } & ({ icon: LucideIcon } | { drawing: React.ReactNode });

// One choice among few, each in a block with its icon or a drawing. Native radios fill the blocks: the arrows, the focus and the
// name of the form are the ones of the browser, and the props are the ones that `register` gives.
export function BlockField({
  legend,
  groups,
  error,
  chosen,
  ...input
}: Omit<React.ComponentProps<"input">, "type" | "value" | "id" | "className"> & {
  legend: string;
  // A title only when there is more than one group.
  groups: { label?: string; options: Option[] }[];
  error?: string;
  // For a form without `register`: the value that is marked now.
  chosen?: string;
}) {
  const id = useId();
  return (
    <fieldset
      role="radiogroup"
      aria-labelledby={`${id}-legend`}
      aria-invalid={Boolean(error)}
      aria-describedby={error && `${id}-error`}
      className="min-w-0 space-y-4"
    >
      <FieldLegend id={`${id}-legend`} variant="label" className="mb-2 wrap-anywhere">
        {legend}
      </FieldLegend>
      {/* Before the blocks: with many of them, below it would be out of sight. */}
      {error && (
        <FieldError id={`${id}-error`} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
      {groups.map(({ label, options }, index) => (
        <div key={index} role={label && "group"} aria-labelledby={label && `${id}-${index}`} className="space-y-2">
          {label && (
            <p id={`${id}-${index}`} className="text-sm text-muted-foreground">
              {label}
            </p>
          )}
          {/* Three, or as many as fit with the longest word whole: two at 320px, one with large text. */}
          <div className="grid grid-cols-[repeat(auto-fill,minmax(max(6.4rem,calc((100%-1.1rem)/3)),1fr))] gap-2">
            {options.map((option) => (
              <label
                key={option.value}
                className="relative flex min-h-21 min-w-0 flex-col justify-center gap-2 rounded-xl border bg-card px-1.75 py-2.5 text-[0.8125rem] leading-tight font-semibold md:px-2.5 md:text-sm hover:border-input has-checked:border-foreground has-checked:bg-accent has-checked:text-accent-foreground has-checked:ring-1 has-checked:ring-foreground has-checked:ring-inset has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-ring forced-colors:has-checked:border-[Highlight]"
              >
                <input
                  {...input}
                  type="radio"
                  value={option.value}
                  {...(chosen !== undefined && { checked: option.value === chosen })}
                  className="absolute inset-0 size-full scroll-my-24 cursor-pointer opacity-0"
                />
                {"icon" in option ? <option.icon className="size-5.5 shrink-0" aria-hidden /> : option.drawing}
                {option.label}
              </label>
            ))}
          </div>
        </div>
      ))}
    </fieldset>
  );
}
