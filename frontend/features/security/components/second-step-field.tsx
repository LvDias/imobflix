import { FormField } from "@/components/shared/form-field";
import { CodeField } from "@/components/shared/code-field";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

export type CodeKind = "app" | "recovery";

export function SecondStepField({
  kind,
  error,
  input,
  onKind,
}: {
  kind: CodeKind;
  error?: string;
  input: React.ComponentProps<"input">;
  onKind: (kind: CodeKind) => void;
}) {
  return (
    <div className="space-y-2">
      {kind === "app" ? (
        <FormField
          key="app"
          label="Código do aplicativo"
          help="Cada código vale uma vez. Se acabou de usar um, espere o próximo."
          error={error}
        >
          {(field) => <CodeField {...field} {...input} autoComplete="off" />}
        </FormField>
      ) : (
        <FormField key="recovery" label="Código de recuperação" error={error}>
          {(field) => (
            <Input
              {...field}
              {...input}
              type="text"
              data-not-kept
              autoComplete="off"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              className="font-mono md:h-11"
            />
          )}
        </FormField>
      )}
      <Button
        type="button"
        variant="link"
        className="h-11 px-0"
        onClick={() => onKind(kind === "app" ? "recovery" : "app")}
      >
        {kind === "app" ? "Usar um código de recuperação" : "Usar o código do aplicativo"}
      </Button>
      {kind === "recovery" && (
        <p className="text-sm text-muted-foreground">
          Perdeu o celular e os códigos? <SupportContact />
        </p>
      )}
    </div>
  );
}
