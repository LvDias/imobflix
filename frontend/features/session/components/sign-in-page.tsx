"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { Suspense, useEffect, useSyncExternalStore } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { requiredField, serverFailed, submitFailed, tooManyAttempts } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { SupportAddress } from "@/components/shared/support-contact";
import { useSignUpAccess } from "@/components/shared/use-sign-up-access";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { brandName } from "@/lib/brand";
import { replaceDocument, returnPath, signInNotices, useCurrentUser } from "@/lib/session";
import { useSignIn } from "../api/use-sign-in";

const schema = z.object({
  email: z.string().trim().min(1, requiredField),
  password: z.string().min(1, requiredField),
});

const subscribeNever = () => () => {};

const linkClass = "text-primary underline underline-offset-4";

export function SignInPage() {
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const { isSuccess: signedIn, isFetching } = useCurrentUser();
  const { mutateAsync, isIdle, isSuccess, error } = useSignIn();
  // Asked with the first attempt, whatever its answer: the help must not tell one e-mail from another.
  const { data: signUpAccess } = useSignUpAccess(!isIdle);
  const { control, formState, handleSubmit, register, setError, setFocus, setValue } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { email: "", password: "" },
  });
  const password = useWatch({ control, name: "password" });
  const refusedEmail = error instanceof ApiError && error.detail?.field === "email";
  const alreadySignedIn = signedIn && !isFetching && isIdle;

  useEffect(() => {
    if (alreadySignedIn) replaceDocument("/");
  }, [alreadySignedIn]);

  const submit = handleSubmit(async (values) => {
    try {
      const status = await mutateAsync(values);
      switch (status) {
        case "signed_in":
          return replaceDocument(returnPath(window.location.search));
        case "verification_required":
          return replaceDocument("/cadastro/verificacao");
        case "second_step_required":
          return replaceDocument(`/entrar/verificacao${window.location.search}`);
      }
    } catch (failure) {
      if (!(failure instanceof ApiError)) return;
      if (failure.status === 401) {
        setValue("password", "");
        setFocus("password");
      }
      if (failure.status === 422 && failure.detail?.field === "email") {
        setError("email", { message: failure.detail.message }, { shouldFocus: true });
      }
    }
  });

  return (
    <div className="space-y-6">
      <PageHeader title="Entrar" description={`${brandName}: clientes, negócios e finanças do corretor de imóveis.`} />
      <Suspense>
        <Notice />
      </Suspense>
      <form noValidate method="post" onSubmit={submit}>
        <fieldset disabled={!interactive} className="space-y-6">
          {error && !refusedEmail && <FormAlert>{failureText(error, signUpAccess)}</FormAlert>}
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
          <div className="space-y-2">
            <FormField label="Senha" error={formState.errors.password?.message}>
              {(field) => (
                <PasswordField {...field} {...register("password")} value={password} autoComplete="current-password" />
              )}
            </FormField>
            <Link href="/recuperar-senha" className={`inline-flex min-h-11 items-center rounded-md text-sm ${linkClass}`}>
              Esqueci minha senha
            </Link>
          </div>
          <SubmitButton pending={formState.isSubmitting || isSuccess} pendingLabel="Entrando…">
            Entrar
          </SubmitButton>
        </fieldset>
      </form>
      <p className="text-sm">
        Ainda não tem cadastro?{" "}
        <Link href="/cadastro" className={`font-semibold ${linkClass}`}>
          Fazer cadastro
        </Link>
      </p>
      {process.env.NEXT_PUBLIC_SUPPORT_EMAIL && (
        <p className="text-sm">
          Dúvidas? <SupportAddress />
        </p>
      )}
    </div>
  );
}

function Notice() {
  const notice = useSearchParams().get("aviso");
  const text = Object.entries(signInNotices).find(([key]) => key === notice)?.[1];
  if (!text) return null;
  return (
    <Alert role="status">
      <Info aria-hidden />
      <AlertDescription>{text}</AlertDescription>
    </Alert>
  );
}

function failureText(error: Error, signUpAccess: ReturnType<typeof useSignUpAccess>["data"]) {
  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 401) {
    return (
      <>
        <p>E-mail ou senha incorretos.</p>
        {signUpAccess && (
          <p>
            Não terminou o cadastro?{" "}
            {signUpAccess === "closed"
              ? "Abra de novo o link do convite, neste navegador. Se ele não vale mais, peça outro a quem convidou você."
              : "Faça o cadastro de novo com o mesmo e-mail."}
          </p>
        )}
      </>
    );
  }
  if (error instanceof ApiError && status === 429) {
    return (
      <>
        <p>{tooManyAttempts(error.retryAfter)}</p>
        <p>
          Não lembra a senha? Toque em{" "}
          <Link href="/recuperar-senha" className={linkClass}>
            Esqueci minha senha
          </Link>
          .
        </p>
      </>
    );
  }
  return status ? serverFailed : submitFailed;
}
