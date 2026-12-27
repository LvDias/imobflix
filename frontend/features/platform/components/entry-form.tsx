import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { Info } from "lucide-react";
import { CodeField } from "@/components/shared/code-field";
import { failureText } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api, ApiError } from "@/lib/api/client";
import { entrySchemas } from "../schemas/entry";
import { isOfTheArea, useArea, type Entry } from "./area-context";

const refusedTexts = {
  password: "Senha incorreta.",
  code: "Código incorreto ou já usado. Espere o próximo código do aplicativo.",
};

export function EntryForm({
  hasTwoFactor,
  hasEnded,
  onEntered,
  onDoubt,
}: {
  hasTwoFactor: boolean;
  hasEnded: boolean;
  onEntered: (entry: Entry) => void;
  // After a lost answer: the code may have been spent, with the door open.
  onDoubt: () => Promise<unknown>;
}) {
  return (
    <div className="max-w-md space-y-6">
      <PageHeader
        title="Área da equipe"
        description={hasTwoFactor ? "Confirme que é você. A entrada vale por 4 horas nesta sessão." : undefined}
      />
      {hasEnded && hasTwoFactor && (
        <Alert>
          <Info aria-hidden />
          <AlertDescription className="text-foreground">Sua entrada terminou. Confirme que é você para continuar.</AlertDescription>
        </Alert>
      )}
      {hasTwoFactor ? (
        <Form onEntered={onEntered} onDoubt={onDoubt} />
      ) : (
        <p>Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe.</p>
      )}
    </div>
  );
}

function Form({ onEntered, onDoubt }: { onEntered: (entry: Entry) => void; onDoubt: () => Promise<unknown> }) {
  const { ask } = useArea();
  const [kind, setKind] = useState<keyof typeof entrySchemas>("app");
  const [failure, setFailure] = useState<Error>();
  const { clearErrors, control, formState, handleSubmit, register, setError, setValue } = useForm({
    resolver: zodResolver(entrySchemas[kind]),
    defaultValues: { password: "", code: "" },
  });
  const password = useWatch({ control, name: "password" });

  const submit = handleSubmit(async (body) => {
    setFailure(undefined);
    try {
      onEntered((await ask(() => api.POST("/api/platform/entries", { body }))).data);
    } catch (error) {
      if (!(error instanceof Error) || isOfTheArea(error)) return;
      const field = error instanceof ApiError && error.status === 422 ? error.detail?.field : undefined;
      if (field === "password" || field === "code") return setError(field, { message: refusedTexts[field] }, { shouldFocus: true });
      if (isUnconfirmed(error)) await onDoubt();
      setFailure(error);
    }
  });

  return (
    <form noValidate method="post" onSubmit={submit} className="space-y-6">
      {failure && <FormAlert>{failureText(failure)}</FormAlert>}
      <FormField label="Senha" error={formState.errors.password?.message}>
        {(field) => <PasswordField {...field} {...register("password")} value={password} autoComplete="current-password" />}
      </FormField>
      <div className="space-y-2">
        {kind === "app" ? (
          <FormField key="app" label="Código do aplicativo" error={formState.errors.code?.message}>
            {(field) => <CodeField {...field} {...register("code")} autoComplete="one-time-code" />}
          </FormField>
        ) : (
          <FormField key="recovery" label="Código de recuperação" error={formState.errors.code?.message}>
            {(field) => (
              <Input
                {...field}
                {...register("code")}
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
          variant="link"
          className="h-11 px-0"
          onClick={() => {
            setValue("code", "");
            clearErrors("code");
            setKind(kind === "app" ? "recovery" : "app");
          }}
        >
          {kind === "app" ? "Usar um código de recuperação" : "Usar o código do aplicativo"}
        </Button>
      </div>
      <SubmitButton pending={formState.isSubmitting} pendingLabel="Entrando…">
        Entrar na área
      </SubmitButton>
    </form>
  );
}
