"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, ExternalLink, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useSyncExternalStore } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { PhoneField } from "@/components/shared/phone-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldError } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ApiError } from "@/lib/api/client";
import { legalVersion, marketingConsentText } from "@/lib/legal";
import { replaceDocument, useCurrentUser } from "@/lib/session";
import { useCreateSignUp, useCurrentSignUp } from "../api/use-sign-up";
import { FreshOnReturn } from "./fresh-on-return";
import { linkClass } from "./link-class";
import { phoneSchema } from "./phone-schema";
import { readSignUpDraft, saveSignUpDraft } from "./sign-up-draft";

const schema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "Informe seu nome.")
    .refine((name) => [...name].length <= 120, "Use no máximo 120 caracteres."),
  email: z
    .string()
    .trim()
    .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, "Informe um e-mail válido, como nome@exemplo.com."),
  phone: phoneSchema,
  password: z.string().superRefine((password, context) => {
    const message = passwordError(password);
    if (message) context.addIssue({ code: "custom", message });
  }),
  terms: z.boolean().refine(Boolean, "Para continuar, aceite os termos."),
  marketing_consent: z.boolean(),
});

const formFields = schema.keyof();
const subscribeNever = () => () => {};

export function SignUpPage() {
  return (
    <FreshOnReturn>
      <SignUpContent />
    </FreshOnReturn>
  );
}

function SignUpContent() {
  const { isSuccess, isFetching } = useCurrentUser();
  const creation = useCreateSignUp();
  const inProgress = useCurrentSignUp().isSuccess && (creation.isIdle || creation.isError);

  const signedIn = isSuccess && !isFetching && creation.isIdle;

  useEffect(() => {
    if (signedIn) replaceDocument("/");
  }, [signedIn]);

  return (
    <div className="space-y-6">
      <PageHeader
        title="Fazer cadastro"
        description="Depois desta etapa, vamos confirmar seu e-mail e seu celular."
      />
      {inProgress && (
        <Alert role="status">
          <Info aria-hidden />
          <AlertDescription>
            <p>Você tem um cadastro em andamento.</p>
            <Link href="/cadastro/verificacao" className={`inline-flex min-h-11 items-center ${linkClass}`}>
              Continuar de onde parei
            </Link>
          </AlertDescription>
        </Alert>
      )}
      <SignUpForm creation={creation} />
      <p className="text-sm">
        Já tem cadastro?{" "}
        <Link href="/entrar" className={`font-semibold ${linkClass}`}>
          Entrar
        </Link>
      </p>
    </div>
  );
}

function SignUpForm({ creation }: { creation: ReturnType<typeof useCreateSignUp> }) {
  const router = useRouter();
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const { mutateAsync, isPending, isSuccess, error } = creation;
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { ...readSignUpDraft(), password: "", terms: false, marketing_consent: false },
  });
  const { errors } = formState;
  const password = useWatch({ control, name: "password" });
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;

  const submit = handleSubmit(async (values) => {
    try {
      await mutateAsync({
        ...values,
        terms_version: legalVersion.number,
        marketing_consent_version: legalVersion.number,
      });
    } catch (failure) {
      const detail = failure instanceof ApiError ? failure.detail : undefined;
      const refused = formFields.safeParse(detail?.field);
      if (refused.success) setError(refused.data, { message: detail?.message }, { shouldFocus: true });
      return;
    }
    saveSignUpDraft({ name: values.name, email: values.email, phone: values.phone });
    router.push("/cadastro/verificacao");
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={!interactive} className="space-y-6">
        {error && !field && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{failureText(error)}</FormAlert>
          </div>
        )}
        <FormField label="Nome completo" error={errors.name?.message}>
          {(props) => <Input {...props} {...register("name")} autoComplete="name" className="md:h-11" />}
        </FormField>
        <FormField label="E-mail" error={errors.email?.message}>
          {(props) => (
            <Input
              {...props}
              {...register("email")}
              type="email"
              autoComplete="email"
              autoCapitalize="none"
              spellCheck={false}
              className="md:h-11"
            />
          )}
        </FormField>
        <FormField
          label="Celular com DDD"
          help="Use um número com WhatsApp. O código chega por lá."
          error={errors.phone?.message}
        >
          {(props) => <PhoneField {...props} {...register("phone")} className="md:h-11" />}
        </FormField>
        <FormField label="Senha" error={errors.password?.message}>
          {(props) => (
            <PasswordField
              {...props}
              {...register("password")}
              value={password}
              showRules
              autoComplete="new-password"
            />
          )}
        </FormField>
        <div className="space-y-2">
          <Controller
            control={control}
            name="terms"
            render={({ field: { value, onChange, ...props } }) => (
              <CheckboxRow
                {...props}
                checked={value}
                onCheckedChange={(checked) => onChange(checked === true)}
                label="Li e aceito os Termos de uso e a Política de privacidade."
                error={errors.terms?.message}
              />
            )}
          />
          <div className="flex flex-wrap items-center gap-x-4 pl-7 text-sm">
            <LegalLink href="/termos" label="Termos de uso" />
            <LegalLink href="/privacidade" label="Política de privacidade" />
            <p className="text-muted-foreground">
              Versão {legalVersion.number}, de {legalVersion.date}.
            </p>
          </div>
        </div>
        <Controller
          control={control}
          name="marketing_consent"
          render={({ field: { value, onChange, ...props } }) => (
            <CheckboxRow
              {...props}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              label={marketingConsentText}
              hint="(opcional)"
              error={errors.marketing_consent?.message}
            />
          )}
        />
        <SubmitButton pending={isPending || isSuccess} pendingLabel="Enviando…">
          Continuar
        </SubmitButton>
      </fieldset>
    </form>
  );
}

function CheckboxRow({
  label,
  hint,
  error,
  ...props
}: React.ComponentProps<typeof Checkbox> & { label: string; hint?: string; error?: string }) {
  const id = useId();
  const describedBy = [error && `${id}-error`, hint && `${id}-hint`].filter(Boolean).join(" ");
  return (
    <div>
      <Label htmlFor={id} className="min-h-11 leading-snug font-normal">
        <Checkbox
          {...props}
          id={id}
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy || undefined}
        />
        {label}
      </Label>
      {hint && (
        <p id={`${id}-hint`} className="pl-7 text-sm text-muted-foreground">
          {hint}
        </p>
      )}
      {error && (
        <FieldError id={`${id}-error`} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
    </div>
  );
}

function LegalLink({ href, label }: { href: string; label: string }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener"
      aria-label={`${label} (abre em nova aba)`}
      className="inline-flex min-h-11 items-center gap-1 text-primary underline"
    >
      {label}
      <ExternalLink className="size-4" aria-hidden />
    </a>
  );
}
