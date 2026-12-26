"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ExternalLink } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { Delayed } from "@/components/shared/delayed";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { PhoneField } from "@/components/shared/phone-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { isUnconfirmed, useSheetPlace } from "@/components/shared/form-sheet";
import { SupportAddress } from "@/components/shared/support-contact";
import { useSignUpAccess } from "@/components/shared/use-sign-up-access";
import { useTermsInForce } from "@/components/shared/use-terms-in-force";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { brandName } from "@/lib/brand";
import { legalVersions, marketingConsentText, marketingConsentVersion, versionText } from "@/lib/legal";
import { replaceDocument, useCurrentUser } from "@/lib/session";
import { useCreateSignUp, useCurrentSignUp } from "../api/use-sign-up";
import { ContinueNotice } from "./continue-sign-up";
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
  const access = useSignUpAccess();
  const inProgress = useCurrentSignUp().isSuccess && (creation.isIdle || creation.isError);

  const signedIn = isSuccess && !isFetching && creation.isIdle;

  useEffect(() => {
    if (signedIn) replaceDocument("/");
  }, [signedIn]);

  const continueNotice = inProgress && <ContinueNotice />;

  if (access.isPending) {
    return (
      <Delayed>
        <div aria-busy="true" className="space-y-6">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-8 w-48" />
          <Skeleton className="h-11 w-full" />
          <Skeleton className="h-11 w-full" />
        </div>
      </Delayed>
    );
  }
  if (access.data === "closed") {
    return (
      <div className="space-y-6">
        <PageHeader
          title="O cadastro está fechado no momento"
          description={`O ${brandName} é um sistema para corretores de imóveis cuidarem de clientes, negócios e finanças. Por enquanto, só se cadastra quem recebe um convite de quem já usa.`}
          details={<p className="text-sm">Recebeu um convite? Abra o link do e-mail neste navegador.</p>}
        />
        {continueNotice}
        <div className="space-y-3">
          <p className="text-sm">Já tem cadastro?</p>
          <Button asChild className="h-11 w-full">
            <Link href="/entrar">Entrar</Link>
          </Button>
          {process.env.NEXT_PUBLIC_SUPPORT_EMAIL && (
            <p className="text-sm">
              Dúvidas? <SupportAddress />
            </p>
          )}
        </div>
      </div>
    );
  }
  return (
    <div className="space-y-6">
      <PageHeader
        title="Fazer cadastro"
        description="Depois desta etapa, vamos confirmar seu e-mail e seu celular."
      />
      {continueNotice}
      <SignUpForm creation={creation} invited={access.data === "invited"} />
      <p className="text-sm">
        Já tem cadastro?{" "}
        <Link href="/entrar" className={`font-semibold ${linkClass}`}>
          Entrar
        </Link>
      </p>
    </div>
  );
}

function SignUpForm({ creation, invited }: { creation: ReturnType<typeof useCreateSignUp>; invited: boolean }) {
  const router = useRouter();
  const placeOf = useSheetPlace();
  const interactive = useSyncExternalStore(subscribeNever, () => true, () => false);
  const { mutateAsync, isPending, isSuccess, error } = creation;
  const terms = useTermsInForce();
  const termsProblem = useRef<HTMLDivElement>(null);
  const { control, formState, handleSubmit, register, setError, setFocus } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { ...readSignUpDraft(), password: "", terms: false, marketing_consent: false },
  });
  const { errors, isSubmitting } = formState;
  const password = useWatch({ control, name: "password" });
  const inForce = legalVersions.find(({ number }) => number === terms.data);
  const isUnknown = terms.data !== undefined && !inForce;
  // A tick holds only for the version it was given to: another one may start with the page open. Given before the version was
  // read, it holds only when the site has a single one: with more, nobody knows which text the person opened.
  const [tickedOn, setTickedOn] = useState<string>();
  const isTicked = useWatch({ control, name: "terms" });
  const holdsFor = (version: string) => (tickedOn ? tickedOn === version : legalVersions.length === 1);
  const isStale = Boolean(isTicked && inForce && !holdsFor(inForce.number));
  const ofVersion = inForce ? `/${inForce.number}` : "";
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;

  const retryTerms = async () => {
    const { data } = await terms.refetch();
    if (data && legalVersions.some(({ number }) => number === data) && (!isTicked || holdsFor(data))) setFocus("terms");
    else termsProblem.current?.focus();
  };

  const submit = async (values: z.output<typeof schema>) => {
    const version = terms.data ?? (await terms.refetch()).data;
    if (!version || !holdsFor(version) || !legalVersions.some(({ number }) => number === version)) {
      termsProblem.current?.focus();
      return;
    }
    setTickedOn(version);
    try {
      await mutateAsync({
        ...values,
        terms_version: version,
        marketing_consent_version: marketingConsentVersion,
      });
    } catch (failure) {
      const detail = failure instanceof ApiError ? failure.detail : undefined;
      const refused = formFields.safeParse(detail?.field);
      if (refused.data === "terms" && (await terms.refetch()).data !== version) {
        termsProblem.current?.focus();
        return;
      }
      if (refused.success) setError(refused.data, { message: detail?.message }, { shouldFocus: true });
      return;
    }
    saveSignUpDraft({ name: values.name, email: values.email, phone: values.phone });
    // Whoever already left goes on from Entrar, or from here on the way back.
    if (placeOf() === "shown") router.push("/cadastro/verificacao");
  };

  return (
    <form noValidate method="post" onSubmit={(event) => void handleSubmit(submit)(event)}>
      <fieldset disabled={!interactive} className="space-y-6">
        {error && !field && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              {isUnconfirmed(error)
                ? maybeDone(error, "o cadastro foi enviado", "toque de novo em Continuar; se chegar mais de um código, use os últimos")
                : (closedText(error) ?? failureText(error))}
            </FormAlert>
          </div>
        )}
        <FormField label="Nome completo" error={errors.name?.message}>
          {(props) => <Input {...props} {...register("name")} autoComplete="name" className="md:h-11" />}
        </FormField>
        <FormField
          label="E-mail"
          help={invited ? "Use o e-mail que recebeu o convite." : undefined}
          error={errors.email?.message}
        >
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
                checked={value && !isStale}
                onCheckedChange={(checked) => {
                  onChange(checked === true);
                  setTickedOn(terms.data);
                }}
                label="Li e aceito os Termos de uso e a Política de privacidade."
                error={errors.terms?.message}
              />
            )}
          />
          <div className="flex flex-wrap items-center gap-x-4 pl-7 text-sm">
            <LegalLink href={`/termos${ofVersion}`} label="Termos de uso" />
            <LegalLink href={`/privacidade${ofVersion}`} label="Política de privacidade" />
            {inForce && <p className="text-muted-foreground">{versionText(inForce)}</p>}
          </div>
          <div ref={termsProblem} tabIndex={-1}>
            {terms.data === undefined && terms.errorUpdateCount > 0 && (
              <FormAlert>
                <p>Não foi possível conferir a versão dos termos. O que você digitou continua aqui.</p>
                <Button
                  variant="outline"
                  type="button"
                  className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
                  aria-disabled={terms.isFetching}
                  onClick={terms.isFetching ? undefined : retryTerms}
                >
                  {terms.isFetching ? "Tentando…" : "Tentar novamente"}
                </Button>
              </FormAlert>
            )}
            {isStale && (
              <FormAlert>
                {tickedOn
                  ? "Os termos mudaram. Leia de novo e aceite."
                  : "Só agora foi possível conferir a versão dos termos. Leia esta versão e aceite."}{" "}
                O que você digitou continua aqui.
              </FormAlert>
            )}
            {isUnknown && (
              <FormAlert>
                Os termos mudaram. Recarregue a página, leia de novo e aceite. Você vai precisar preencher de novo.
              </FormAlert>
            )}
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
        <SubmitButton pending={isSubmitting || isPending || isSuccess} pendingLabel="Enviando…">
          Continuar
        </SubmitButton>
      </fieldset>
    </form>
  );
}

function closedText(error: Error) {
  return error instanceof ApiError && error.detail?.code === "sign_up_closed" ? error.detail.message : undefined;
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
