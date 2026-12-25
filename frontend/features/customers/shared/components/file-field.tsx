import { useRef, useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { useProblemInSight } from "@/components/shared/scroll-to-problem";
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
  const { press, showProblem } = useProblemInSight();
  // Said over the file and the error of that moment: another file, or a newer error of the form, takes its place.
  const [refusal, setRefusal] = useState<{ text: string; file: File | null; error?: string }>();
  const refused = refusal?.file === file && refusal.error === error ? refusal.text : undefined;
  const [tries, setTries] = useState(0);

  function choose(chosen: File | undefined) {
    if (!chosen) return;
    const problem = fileProblem(chosen);
    const kept = file ? `${chosen.name} não entrou, e o arquivo de antes continua. ` : "";
    setRefusal(problem ? { text: kept + problem, file, error } : undefined);
    setTries(tries + 1);
    if (!problem) onChange(chosen);
  }

  return (
    <FormField
      label={label}
      help={help}
      error={
        refused ? (
          // No submit takes the focus to it, so it is announced: the same one again too.
          <span key={tries} ref={showProblem} role="alert" className="wrap-anywhere">
            {refused}
          </span>
        ) : (
          error
        )
      }
    >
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
              onClick={(event) => {
                if (disabled) return;
                press(event.currentTarget);
                inputRef.current?.click();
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
