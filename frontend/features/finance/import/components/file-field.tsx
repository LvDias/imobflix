import { useId, useRef } from "react";
import { FileText } from "lucide-react";
import { FieldProblem } from "@/components/shared/field-problem";
import { Button } from "@/components/ui/button";

function sizeText(bytes: number) {
  const kilobytes = bytes / 1024;
  const [size, unit] = kilobytes < 1024 ? [Math.ceil(kilobytes), "KB"] : [kilobytes / 1024, "MB"];
  return `${size.toLocaleString("pt-BR", { maximumFractionDigits: 1 })} ${unit}`;
}

export function FileField({
  label,
  help,
  file,
  error,
  progress,
  buttonRef,
  onChange,
}: {
  label: string;
  help: string;
  file: File | null;
  error?: string;
  progress?: number;
  buttonRef: React.Ref<HTMLButtonElement>;
  onChange: (file: File) => void;
}) {
  const id = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  return (
    <div role="group" aria-labelledby={`${id}-label`} className="space-y-2">
      <p id={`${id}-label`} className="text-sm font-semibold">
        {label}
      </p>
      {file && (
        <p id={`${id}-file`} className="flex gap-2 text-sm">
          <FileText className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
          <span className="min-w-0 wrap-anywhere">
            {file.name} <span className="whitespace-nowrap text-muted-foreground tabular-nums">({sizeText(file.size)})</span>
          </span>
        </p>
      )}
      <input
        ref={inputRef}
        type="file"
        hidden
        aria-label={label}
        onChange={(event) => {
          const chosen = event.target.files?.[0];
          if (chosen) onChange(chosen);
          event.target.value = "";
        }}
      />
      <Button
        ref={buttonRef}
        type="button"
        variant="outline"
        className="h-11 md:h-9"
        aria-describedby={[error && `${id}-error`, file && `${id}-file`, `${id}-help`].filter(Boolean).join(" ")}
        onClick={() => inputRef.current?.click()}
      >
        {file ? "Trocar arquivo" : "Escolher arquivo"}
      </Button>
      {progress !== undefined && (
        <div className="space-y-1">
          <progress aria-label="Envio do arquivo" value={progress} className="block h-2 w-full accent-primary" />
          <p aria-hidden className="text-sm tabular-nums">
            Enviando… {Math.floor(progress * 100)}%
          </p>
        </div>
      )}
      {error && <FieldProblem id={`${id}-error`}>{error}</FieldProblem>}
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        {help}
      </p>
    </div>
  );
}
