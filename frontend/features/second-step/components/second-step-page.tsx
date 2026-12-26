"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useId, useState, useSyncExternalStore } from "react";
import { flushSync } from "react-dom";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { requiredField } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SubmitButton } from "@/components/shared/submit-button";
import { SupportAddress } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath } from "@/lib/session";
import { useSecondStep } from "../api/use-second-step";

const requiredCode = z.string().trim().min(1, requiredField);

const kinds = {
  app: {
    schema: z.object({ code: requiredCode.regex(/^\d{6}$/, "Digite os 6 números do código.") }),
    text: "Digite o código de 6 dígitos do seu aplicativo autenticador.",
    label: "Código do aplicativo",
    refused: "Código incorreto. Confira e tente de novo. Espere o próximo código do aplicativo.",
    // The code works once, and may have been spent.
    afterDoubt: "digite o próximo código que o aplicativo mostrar",
    switchLabel: "Usar um código de recuperação",
  },
  recovery: {
    schema: z.object({ code: requiredCode }),
    text: "Digite um dos códigos que você guardou ao ativar a verificação. Cada um funciona uma vez.",
    label: "Código de recuperação",
    refused: "Código incorreto ou já usado.",
    afterDoubt: "toque de novo em Confirmar; se este código for recusado, ele já foi usado: digite outro",
    switchLabel: "Usar o aplicativo autenticador",
  },
};

const subscribeNever = () => () => {};

// Turning it off also takes a code: without the phone, the last one is the only way.
function recoveryNotice(left: number) {
  if (left === 0) {
    return {
      warning:
        "Você usou seu último código de recuperação. Se ainda tem o aplicativo, desative e ative a verificação em Segurança para gerar outros. Se não tem, não saia desta conta e fale com o suporte.",
    };
  }
  if (left === 1) {
    return {
      warning:
        "Você usou um código de recuperação. Resta 1. Se você perdeu o celular, use este último agora em Segurança para desativar a verificação: sem ele, não dá para desativar nem entrar de novo.",
    };
  }
  return `Você usou um código de recuperação. Restam ${left}.`;
}

export function SecondStepPage({ returnTo }: { returnTo: string }) {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const textId = useId();
  const [kind, setKind] = useState<keyof typeof kinds>("app");
  const { schema, text, label, refused, afterDoubt, switchLabel } = kinds[kind];
  const { mutateAsync, reset: resetRequest, isPending, isSuccess, error } = useSecondStep();
  const { formState, handleSubmit, register, reset, setError, setFocus } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { code: "" },
  });
  const ended = error instanceof ApiError && error.status === 401;
  const refusedCode = error instanceof ApiError && error.detail?.field === "code";
  const busy = isPending || isSuccess || ended;

  const submit = handleSubmit(async ({ code }) => {
    if (busy) return;
    try {
      const left = await mutateAsync(code);
      replaceDocument(returnTo, typeof left === "number" ? recoveryNotice(left) : undefined);
    } catch (failure) {
      if (!(failure instanceof ApiError)) return;
      if (failure.status === 401) replaceDocument(signInPath({ notice: "entre-de-novo", returnTo }));
      if (failure.detail?.field === "code") {
        setError("code", { message: refused });
        setFocus("code", { shouldSelect: true });
      }
    }
  });

  const switchKind = () => {
    if (busy) return;
    resetRequest();
    reset();
    flushSync(() => setKind(kind === "app" ? "recovery" : "app"));
    setFocus("code");
  };

  return (
    <div className="space-y-6">
      <div className="space-y-1">
        <PageHeader title="Verificação em duas etapas" />
        <p id={textId} className="text-sm text-muted-foreground">
          {text}
        </p>
      </div>
      <form noValidate method="post" onSubmit={submit}>
        <fieldset disabled={!interactive} className="space-y-6">
          {error && !ended && !refusedCode && (
            <FormAlert>
              {isUnconfirmed(error) ? maybeDone(error, "você entrou", afterDoubt) : failureText(error)}
            </FormAlert>
          )}
          <FormField label={label} error={formState.errors.code?.message}>
            {({ "aria-describedby": describedBy, ...field }) => {
              const props = {
                ...field,
                ...register("code"),
                "aria-describedby": [describedBy, textId].filter(Boolean).join(" "),
              };
              return kind === "app" ? (
                <CodeField {...props} autoComplete="one-time-code" />
              ) : (
                <Input
                  {...props}
                  type="text"
                  data-not-kept
                  autoComplete="off"
                  autoCapitalize="none"
                  spellCheck={false}
                  className="md:h-11"
                />
              );
            }}
          </FormField>
          <SubmitButton pending={busy} pendingLabel="Confirmando…">
            Confirmar
          </SubmitButton>
        </fieldset>
      </form>
      <div className="flex flex-col items-start gap-2">
        {kind === "recovery" && (
          <p className="text-sm">
            Perdeu o celular e os códigos? <SupportAddress />
          </p>
        )}
        <Button type="button" variant="link" className="h-11 px-0" disabled={!interactive} onClick={switchKind}>
          {switchLabel}
        </Button>
        <Link
          href={signInPath({ returnTo })}
          className="inline-flex min-h-11 items-center rounded-md text-sm text-primary underline underline-offset-4"
        >
          Voltar para o início do acesso
        </Link>
      </div>
    </div>
  );
}
