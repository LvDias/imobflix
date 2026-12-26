"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useState, useSyncExternalStore } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useRequestRecovery } from "../api/use-recovery";

const schema = z.object({
  email: z
    .string()
    .trim()
    .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, "Informe um e-mail válido, como nome@exemplo.com."),
});

// "O pedido", and not "o link": nothing here says whether the e-mail has an account.
function requestFailure(error: Error) {
  if (isUnconfirmed(error)) {
    return maybeDone(error, "o pedido foi enviado", "veja se o e-mail chegou antes de pedir de novo");
  }
  if (!(error instanceof ApiError) || error.status !== 429) return failureText(error);
  return (
    <>
      <p>{failureText(error)}</p>
      <p>Se já chegou um link no seu e-mail ou no spam, abra o mais recente: ele pode ainda valer.</p>
    </>
  );
}

const subscribeNever = () => () => {};

export function RequestPage() {
  const [sentTo, setSentTo] = useState<string>();
  return sentTo ? (
    <RequestSent email={sentTo} onChangeEmail={() => setSentTo(undefined)} />
  ) : (
    <RequestForm onSent={setSentTo} />
  );
}

function RequestForm({ onSent }: { onSent: (email: string) => void }) {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const { mutate, isPending, error } = useRequestRecovery();
  const { formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { email: "" },
  });

  const refusedEmail = error instanceof ApiError && error.detail?.field === "email";

  const submit = handleSubmit(({ email }) => {
    if (isPending) return;
    mutate(email, {
      onSuccess: () => onSent(email),
      onError: (failure) => {
        if (failure instanceof ApiError && failure.detail?.field === "email") {
          setError("email", { message: failure.detail.message }, { shouldFocus: true });
        }
      },
    });
  });

  return (
    <div className="space-y-6">
      <PageHeader
        title="Recuperar senha"
        description="Informe seu e-mail e enviaremos um link para criar uma nova senha."
      />
      <form noValidate method="post" onSubmit={submit}>
        <fieldset disabled={!interactive} className="space-y-6">
          {error && !refusedEmail && <FormAlert>{requestFailure(error)}</FormAlert>}
          <FormField label="E-mail" error={formState.errors.email?.message}>
            {(field) => (
              <Input
                {...field}
                {...register("email")}
                type="email"
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                className="md:h-11"
              />
            )}
          </FormField>
          <SubmitButton pending={isPending} pendingLabel="Enviando…">
            Enviar link
          </SubmitButton>
        </fieldset>
      </form>
      <Link
        href="/entrar"
        className="inline-flex min-h-11 items-center rounded-md text-sm text-primary underline underline-offset-4"
      >
        Voltar para Entrar
      </Link>
    </div>
  );
}

function RequestSent({ email, onChangeEmail }: { email: string; onChangeEmail: () => void }) {
  const { mutate, isPending, isSuccess, error } = useRequestRecovery();
  return (
    <div className="space-y-6">
      <PageHeader title="Confira seu e-mail" />
      <p className="text-sm wrap-anywhere">
        Se {email} tiver um cadastro, o link chega em alguns minutos. Ele vale por 90 minutos e funciona uma vez.
      </p>
      {error && <FormAlert>{requestFailure(error)}</FormAlert>}
      <div className="space-y-2">
        <p className="text-sm">Não chegou? Confira o spam.</p>
        <Button
          type="button"
          variant="outline"
          className="h-11 w-full"
          aria-disabled={isPending}
          onClick={() => {
            if (!isPending) mutate(email);
          }}
        >
          {isPending ? "Enviando…" : "Enviar de novo"}
        </Button>
        <p role="status" className="text-sm empty:sr-only">
          {isSuccess && "Pedido enviado."}
        </p>
      </div>
      <Button type="button" variant="link" className="h-11 px-0" onClick={onChangeEmail}>
        Usar outro e-mail
      </Button>
    </div>
  );
}
