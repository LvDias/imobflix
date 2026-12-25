import { useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { fileProblem, fileTypes, sizeText } from "./document-upload";

// One file that goes with the form, instead of being sent when it is chosen.
export function FileField({
  label,
  help,
  error,
  file,
  onChange,
  disabled,
  ref,
}: {
  label: string;
  help: string;
  error?: string;
  file: File | null;
  onChange: (file: File | null) => void;
  disabled: boolean;
  ref: React.Ref<HTMLButtonElement>;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [refused, setRefused] = useState<string>();

  function choose(chosen: File | undefined) {
    if (!chosen) return;
    const problem = fileProblem(chosen);
    setRefused(problem);
    if (!problem) onChange(chosen);
  }

  return (
    // The refusal comes without a submit to take the focus to it, so it is announced.
    <FormField label={label} help={help} error={refused ? <span role="alert">{refused}</span> : error}>
      {({ id, "aria-describedby": describedBy }) => (
        <>
          <input
            ref={inputRef}
            type="file"
            hidden
            accept={fileTypes.join(",")}
            aria-label="Arquivo"
            onChange={(event) => {
              choose(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
          {file && (
            <p id={`${id}-file`} className="text-sm wrap-anywhere">
              {file.name} ({sizeText(file.size)})
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            <Button
              id={id}
              ref={ref}
              type="button"
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-label={`${label}: ${file ? "trocar arquivo" : "escolher arquivo"}`}
              aria-describedby={[file && `${id}-file`, describedBy].filter(Boolean).join(" ")}
              aria-disabled={disabled}
              onClick={() => {
                if (!disabled) inputRef.current?.click();
              }}
            >
              {file ? "Trocar arquivo" : "Escolher arquivo"}
            </Button>
            {file && !disabled && (
              <Button
                type="button"
                variant="outline"
                className="h-11 md:h-9"
                onClick={() => {
                  onChange(null);
                  document.getElementById(id)?.focus();
                }}
              >
                Tirar arquivo
              </Button>
            )}
          </div>
        </>
      )}
    </FormField>
  );
}
