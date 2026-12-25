"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { newAccounts, newAccountsFor, type AccountKind } from "@/components/shared/account-kind";
import { DocumentField } from "@/components/shared/document-field";
import { documentLabels, invalidDocument, isValidDocument } from "@/components/shared/document-number";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, isTermsOutdated, retryAdvice } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { RadioField } from "@/components/shared/radio-field";
import { SecurityLink } from "@/components/shared/security-link";
import { BackLink } from "@/components/shared/settings-back-link";
import { SignOutButton } from "@/components/shared/sign-out";
import { SubmitButton } from "@/components/shared/submit-button";
import { SupportText } from "@/components/shared/support-contact";
import { TermsRefusal } from "@/components/shared/terms-watch";
import { useNewTermsFirst } from "@/components/shared/use-new-terms-first";
import { useSignUpAccess } from "@/components/shared/use-sign-up-access";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { replaceDocument, signInPath, signOut, useCurrentUser } from "@/lib/session";
import { cn } from "@/lib/utils";
import { useCreateWorkspace } from "../api/use-create-workspace";
import { AccountReady } from "./account-ready";

const name = z
  .string()
  .trim()
  .min(1, "Informe um nome para a conta.")
  .refine((value) => [...value].length <= 80, "Use no máximo 80 caracteres.")
  .refine((value) => !/[\p{C}\p{Zl}\p{Zp}]/u.test(value), "O nome tem um caractere que não pode ser usado.")
  .refine((value) => !/:\/\/|www\.|@/i.test(value), "O nome não pode ter links nem e-mails.");

const isConflict = (error: Error) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

function schemaFor(offersAgency: boolean) {
  const kind = z
    .enum(["", "individual", "agency"])
    .refine((value) => !offersAgency || value !== "", "Escolha o tipo da conta.");
  return z.discriminatedUnion("document_type", [
    z.object({
      kind,
      name,
      document_type: z.literal("cpf"),
      document: z.string().refine((value) => isValidDocument("cpf", value), invalidDocument.cpf),
    }),
    z.object({
      kind,
      name,
      document_type: z.literal("cnpj"),
      document: z.string().refine((value) => isValidDocument("cnpj", value), invalidDocument.cnpj),
    }),
  ]);
}

const formFields = z.enum(["kind", "name", "document"]);
const individual = { value: "individual", label: "Corretor individual", description: "Você trabalha por conta própria." };
const arrivesHere = "Os clientes e imóveis que esperam por você chegam só na conta individual.";
const agency = { value: "agency", label: "Imobiliária", description: "Você convida corretores para a sua equipe." };
const holderTypes = [
  { value: "cpf", label: "Pessoa física (CPF)" },
  { value: "cnpj", label: "Pessoa jurídica (CNPJ)" },
];
const ownsIndividual = "Você já é titular de uma conta individual. Cada pessoa pode ter só uma.";

type User = components["schemas"]["CurrentUserDto"];
type Created = { id: string; name: string };

// With "suspended", the open account is one that Imobflix suspended, and "workspace" comes empty.
type Person = User & Pick<NonNullable<ReturnType<typeof useCurrentUser>["data"]>, "suspended">;

const hasAccount = ({ workspace, workspaces }: User) => Boolean(workspace || workspaces?.length);

// "another" is a further account, for who has one open; "leave" has nothing to do here.
function entryOf(user: Person, kind: AccountKind | undefined) {
  if (!hasAccount(user)) return "first";
  return kind && (user.workspace || user.suspended) && newAccountsFor(user).includes(kind) ? "another" : "leave";
}

export function CreateWorkspacePage({
  kind,
  invited = false,
  waiting,
}: {
  kind?: AccountKind;
  // Only to create this account: a text about joining the one of who invited would stop the person here.
  invited?: boolean;
  waiting?: React.ReactNode;
}) {
  const { data: user, error, isFetching, refetch } = useCurrentUser();
  const termsFirst = useNewTermsFirst(true, true);
  const signedOut = error instanceof ApiError && error.status === 401;
  const sessionEnded = signedOut && Boolean(user);
  // Decided once: the person is read again on focus, and by then the new account may count against the form.
  const [entry, setEntry] = useState<ReturnType<typeof entryOf>>();
  if (user && !entry && !termsFirst) setEntry(entryOf(user, kind));
  const [created, setCreated] = useState<Created>();
  const hasWorkspace = user ? hasAccount(user) : false;
  const leaving = entry === "leave" || (entry === "first" && hasWorkspace);
  const another = entry === "first" ? undefined : kind;
  // Whoever signed up in another browser than the one of the invitation arrives here, one click from an account of their own.
  // With sign-up closed only the browser of the invitation signs up, and it goes to the invitation.
  const signUp = useSignUpAccess(entry === "first" && !leaving && !invited);
  const warnsInvited = !another && !leaving && !invited && signUp.data === "open";

  useEffect(() => {
    if (signedOut) {
      replaceDocument(
        signInPath({ notice: sessionEnded ? "sessao-encerrada" : undefined, returnTo: kind ? newAccounts[kind].path : "/criar-conta" }),
      );
    } else if (leaving) replaceDocument("/");
  }, [signedOut, sessionEnded, leaving, kind]);

  if (termsFirst) return null;
  if (created && another) return <Ready created={created} kind={another} user={user} />;

  return (
    <div className="space-y-6">
      <PageHeader
        before={another && <BackLink href="/">Voltar</BackLink>}
        title={another ? newAccounts[another].label : "Falta só este passo"}
        description={
          another
            ? "Esta conta fica separada das suas outras. Só quem for convidado para ela vê o que for cadastrado nela. Não dá para mudar o tipo depois."
            : "Você já tem o seu acesso. Agora crie a conta onde ficam seus clientes, negócios e finanças. Se alguém ajuda você, dá para convidar depois."
        }
      />
      {user && !leaving && another !== "agency" && waiting}
      {/* In its place while the answer is on the way: arriving later, it would push the form under the finger. */}
      {(warnsInvited || (!another && !leaving && !invited && signUp.isPending)) && (
        <p className={cn("rounded-md border p-3 text-sm", !warnsInvited && "invisible")}>
          Recebeu um convite? Não crie outra conta: abra de novo o link do e-mail, neste navegador.
        </p>
      )}
      {error && !signedOut && !user ? (
        <ErrorState
          description={retryAdvice(error)}
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      ) : (
        <WorkspaceForm
          key={user?.id}
          defaultName={user?.name ?? ""}
          fixedKind={another}
          // Only what waits for who left an agency leads here without an account.
          startsIndividual={!another && kind === "individual" && Boolean(user?.departures_enabled)}
          offersAgency={!another && (user?.agency_creation_enabled ?? false)}
          disabled={!user || signedOut || leaving}
          onCreated={(account) => {
            setCreated(account);
            void refetch();
          }}
        />
      )}
      {!another && (
        <div className="space-y-3 border-t pt-6">
          {!warnsInvited && !invited && (
            <p className="text-sm">
              Recebeu um convite? Abra o link do e-mail para entrar na conta de quem convidou você.
            </p>
          )}
          <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
            <SecurityLink />
            <SignOutButton onSignOut={signOut} />
          </div>
        </div>
      )}
    </div>
  );
}

function Ready({ created, kind, user }: { created: Created; kind: AccountKind; user: User | undefined }) {
  // The owner typed the document of the account that is already open.
  if (created.id === user?.workspace?.id) {
    return (
      <div className="space-y-6">
        <PageHeader title="Esta conta já é sua" description={`Você já está em ${created.name}.`} />
        <Button className="h-11 w-full" onClick={() => replaceDocument("/")}>
          Ir para o Início
        </Button>
      </div>
    );
  }
  return (
    <AccountReady
      title="A conta está pronta"
      description="Ela já aparece na sua lista de contas."
      label="Conta nova"
      account={{ ...created, kind, role: "owner", is_suspended: false }}
      current={user?.workspaces?.find(({ id }) => id === user.workspace?.id)}
    />
  );
}

function WorkspaceForm({
  defaultName,
  fixedKind,
  startsIndividual,
  offersAgency: offersNow,
  disabled,
  onCreated,
}: {
  defaultName: string;
  fixedKind: AccountKind | undefined;
  startsIndividual: boolean;
  offersAgency: boolean;
  disabled: boolean;
  onCreated: (created: Created) => void;
}) {
  // Turned off with the form open, the choice stays: without it, an agency would be sent as an individual account.
  const [offersAgency] = useState(offersNow);
  const { mutateAsync, isPending, isSuccess, error } = useCreateWorkspace();
  const { clearErrors, control, formState, getValues, handleSubmit, register, setError, setValue } = useForm<
    z.infer<ReturnType<typeof schemaFor>>
  >({
    resolver: zodResolver(schemaFor(offersAgency)),
    defaultValues: {
      kind: fixedKind ?? (startsIndividual && offersNow ? "individual" : ""),
      name: fixedKind === "agency" ? "" : defaultName,
      document_type: fixedKind === "agency" ? "cnpj" : "cpf",
      document: "",
    },
  });
  const { errors } = formState;
  const documentType = useWatch({ control, name: "document_type" });
  const kind = useWatch({ control, name: "kind" });
  const isAgency = kind === "agency";
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;
  const documentError = errors.document?.message;

  const clearDocument = () => {
    setValue("document", "");
    clearErrors("document");
  };

  const changeKind = (next: string) => {
    const startingName = (value: string) => (value === "agency" ? "" : defaultName);
    if (getValues("name") === startingName(kind)) {
      setValue("name", startingName(next));
      clearErrors("name");
    }
    const type = next === "agency" ? "cnpj" : getValues("document") ? documentType : "cpf";
    if (type !== documentType) {
      setValue("document_type", type);
      clearDocument();
    }
    // The fields that show up now were not there to be filled in before.
    if (kind === "") clearErrors();
  };

  const submit = handleSubmit(async ({ kind, ...values }) => {
    let created: Created;
    try {
      created = await mutateAsync({ ...values, kind: kind || undefined });
    } catch (failure) {
      if (!(failure instanceof ApiError)) return;
      // Without an account when the page opened, another tab has just created it.
      if (isConflict(failure) && !fixedKind) replaceDocument("/", { warning: ownsIndividual });
      const refused = formFields.safeParse(failure.detail?.field);
      if (refused.success) setError(refused.data, { message: failure.detail?.message }, { shouldFocus: true });
      return;
    }
    if (fixedKind) onCreated(created);
    else replaceDocument("/", "Conta criada.");
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={disabled} className="space-y-6">
        {isTermsOutdated(error) && <TermsRefusal />}
        {error && !field && !isTermsOutdated(error) && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              {error instanceof ApiError && error.detail?.code === "agency_unavailable"
                ? "Ainda não é possível criar conta de imobiliária."
                : isConflict(error)
                  ? ownsIndividual
                  : <SupportText text={failureText(error)} />}
            </FormAlert>
          </div>
        )}
        {offersAgency && (
          <Controller
            control={control}
            name="kind"
            render={({ field: { onChange, ...props } }) => (
              <RadioField
                {...props}
                legend="Tipo da conta"
                help="Não dá para mudar o tipo depois."
                options={startsIndividual ? [{ ...individual, description: arrivesHere }, agency] : [individual, agency]}
                disabled={disabled}
                error={errors.kind?.message}
                className="gap-x-3 gap-y-0 md:grid-cols-2"
                onValueChange={(next) => {
                  onChange(next);
                  changeKind(next);
                }}
              />
            )}
          />
        )}
        {(!offersAgency || kind !== "") && (
          <>
            <FormField
              label="Nome da conta"
              help={isAgency ? "O nome da sua imobiliária." : "Pode ser seu nome profissional."}
              error={errors.name?.message}
            >
              {(props) => <Input {...props} {...register("name")} autoComplete="off" className="md:h-11" />}
            </FormField>
            {!isAgency && (
              <Controller
                control={control}
                name="document_type"
                render={({ field: { onChange, ...props } }) => (
                  <RadioField
                    {...props}
                    legend="Titular da conta"
                    options={holderTypes}
                    disabled={disabled}
                    className="gap-x-3 gap-y-0 md:grid-cols-2"
                    onValueChange={(type) => {
                      onChange(type);
                      clearDocument();
                    }}
                  />
                )}
              />
            )}
            <FormField
              label={documentLabels[documentType]}
              help={`Usamos o ${isAgency ? "CNPJ para identificar a imobiliária" : "documento para identificar o titular"} e evitar contas repetidas. Ele é privado e não aparece nos anúncios.`}
              error={documentError && <SupportText text={documentError} />}
            >
              {(props) => (
                <DocumentField {...props} {...register("document")} documentType={documentType} className="md:h-11" />
              )}
            </FormField>
          </>
        )}
        <SubmitButton pending={isPending || isSuccess} pendingLabel="Criando…">
          {fixedKind ? newAccounts[fixedKind].label : "Criar conta"}
        </SubmitButton>
      </fieldset>
    </form>
  );
}
