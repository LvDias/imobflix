"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath } from "@/lib/session";
import { useResetPassword } from "../api/use-recovery";

const schema = z.object({
  password: z.string().superRefine((password, context) => {
    const message = passwordError(password);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

function takeTokenFromUrl() {
  const token = new URLSearchParams(window.location.hash.slice(1)).get("token");
  if (window.location.hash) window.history.replaceState(null, "", window.location.pathname);
  return token || null;
}

export function ResetPage() {
  const [token, setToken] = useState<string | null>();
  // The link whose last answer was lost, and the one that the API refused: only the same one may have worked before.
  const [unsureToken, setUnsureToken] = useState<string>();
  const [refusedToken, setRefusedToken] = useState<string>();

  useEffect(() => {
    const takeToken = () => {
      setRefusedToken(undefined);
      setToken(takeTokenFromUrl());
    };
    const afterRouterStarts = setTimeout(takeToken);
    window.addEventListener("hashchange", takeToken);
    return () => {
      clearTimeout(afterRouterStarts);
      window.removeEventListener("hashchange", takeToken);
    };
  }, []);

  if (token === null) {
    const mayHaveWorked = refusedToken !== undefined && refusedToken === unsureToken;
    return (
      <div key="invalid" className="space-y-6">
        <PageHeader
          title="Este link não vale mais"
          description={
            mayHaveWorked
              ? "A tentativa anterior pode ter dado certo. Tente entrar com a senha nova. Se não funcionar, peça um novo link."
              : "Ele pode ter expirado ou já ter sido usado."
          }
        />
        {mayHaveWorked && <SignInButton variant="default" />}
        <Button asChild variant={mayHaveWorked ? "outline" : "default"} className="h-11 w-full">
          <Link href="/recuperar-senha">Pedir novo link</Link>
        </Button>
      </div>
    );
  }
  return (
    <div key="form" className="space-y-6">
      <PageHeader title="Criar nova senha" description="Ao salvar, você sairá de todos os aparelhos." />
      <ResetForm
        key={token}
        token={token}
        isUnsure={token !== undefined && token === unsureToken}
        onUnsure={() => setUnsureToken(token)}
        onInvalid={() => {
          setRefusedToken(token);
          setToken((current) => (current === token ? null : current));
        }}
      />
    </div>
  );
}

function SignInButton({ variant }: { variant: "default" | "outline" }) {
  return (
    <Button asChild variant={variant} className="h-11 w-full">
      <Link href={signInPath({})}>Entrar</Link>
    </Button>
  );
}

function ResetForm({
  token,
  isUnsure,
  onUnsure,
  onInvalid,
}: {
  token: string | undefined;
  isUnsure: boolean;
  onUnsure: () => void;
  onInvalid: () => void;
}) {
  const { mutateAsync, isPending, isSuccess, error } = useResetPassword();
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { password: "" },
  });
  const password = useWatch({ control, name: "password" });

  const refusedPassword = error instanceof ApiError && error.detail?.field === "password";
  const isRefused = error !== null && !refusedPassword && !isUnconfirmed(error);

  const submit = handleSubmit(async (values) => {
    if (isPending || isSuccess) return;
    try {
      await mutateAsync({ token, password: values.password });
      replaceDocument(signInPath({ notice: "senha-alterada" }));
    } catch (failure) {
      if (failure instanceof Error && isUnconfirmed(failure)) onUnsure();
      if (!(failure instanceof ApiError)) return;
      if (failure.status === 404) onInvalid();
      if (failure.detail?.field === "password") {
        setError("password", { message: failure.detail.message }, { shouldFocus: true });
      }
    }
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={!token} className="space-y-6">
        {!isPending && (isUnsure || isRefused) && (
          // Above what was pressed. A refused password keeps the focus on its field.
          <div ref={refusedPassword ? undefined : focusOnMount} tabIndex={-1} className="space-y-3">
            {isUnsure && (
              <FormAlert>
                {error && !(error instanceof ApiError) && "Verifique sua conexão. "}
                Não deu para confirmar se a senha foi alterada. Tente entrar com a senha nova.
              </FormAlert>
            )}
            {isRefused && <FormAlert>{failureText(error)}</FormAlert>}
          </div>
        )}
        <FormField label="Nova senha" error={formState.errors.password?.message}>
          {(field) => (
            <PasswordField
              {...field}
              {...register("password")}
              value={password}
              showRules
              autoComplete="new-password"
            />
          )}
        </FormField>
        <SubmitButton pending={isPending || isSuccess} pendingLabel="Salvando…">
          Salvar nova senha
        </SubmitButton>
        {isUnsure && <SignInButton variant="outline" />}
      </fieldset>
    </form>
  );
}
