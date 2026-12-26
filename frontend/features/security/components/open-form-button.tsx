import { useId } from "react";
import { Button } from "@/components/ui/button";
import { buttonClass } from "./inline-form";
import type { FormName, Forms } from "./security-page";

// Opens one form of the page, in the place of the one that is open. A code on its way would be lost, so it waits and says why.
export function OpenFormButton({
  forms,
  form,
  onOpen,
  ...props
}: {
  forms: Forms;
  form: FormName;
  onOpen?: () => void;
} & Pick<React.ComponentProps<typeof Button>, "ref" | "children" | "aria-label">) {
  const id = useId();
  return (
    <div className="space-y-2">
      <Button
        {...props}
        variant="outline"
        className={buttonClass}
        disabled={forms.locked}
        aria-disabled={Boolean(forms.waitsFor)}
        aria-describedby={forms.waitsFor ? id : undefined}
        onClick={() => {
          if (forms.waitsFor) return;
          onOpen?.();
          forms.show(form);
        }}
      />
      {forms.waitsFor && (
        <p id={id} className="text-sm text-muted-foreground">
          {forms.waitsFor}
        </p>
      )}
    </div>
  );
}
