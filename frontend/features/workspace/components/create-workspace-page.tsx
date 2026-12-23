"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { DocumentField } from "@/components/shared/document-field";
import { documentLabels, invalidDocument, isValidDocument } from "@/components/shared/document-number";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { PageHeader } from "@/components/shared/page-header";
import { RadioField } from "@/components/shared/radio-field";
import { SignOutButton } from "@/components/shared/sign-out";
import { SubmitButton } from "@/components/shared/submit-button";
import { SupportContact } from "@/components/shared/support-contact";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath, signOut, useCurrentUser } from "@/lib/session";
import { useCreateWorkspace } from "../api/use-create-workspace";
import { profilePath } from "./profile-path";

const name = z
  .string()
  .trim()
  .min(1, "Informe um nome para a conta.")
  .refine((value) => [...value].length <= 80, "Use no máximo 80 caracteres.")
  .refine((value) => !/[\p{C}\p{Zl}\p{Zp}]/u.test(value), "O nome tem um caractere que não pode ser usado.")
  .refine((value) => !/:\/\/|www\.|@/i.test(value), "O nome não pode ter links nem e-mails.");

const schema = z.discriminatedUnion("document_type", [
  z.object({
    name,
    document_type: z.literal("cpf"),
    document: z.string().refine((value) => isValidDocument("cpf", value), invalidDocument.cpf),
  }),
  z.object({
    name,
    document_type: z.literal("cnpj"),
    document: z.string().refine((value) => isValidDocument("cnpj", value), invalidDocument.cnpj),
  }),
]);

const formFields = z.enum(["name", "document"]);
const holderTypes = [
  { value: "cpf", label: "Pessoa física (CPF)" },
  { value: "cnpj", label: "Pessoa jurídica (CNPJ)" },
];
const supportText = "Fale com o suporte.";

export function CreateWorkspacePage() {
  const { data: user, error, isFetching, refetch } = useCurrentUser();
  const signedOut = error instanceof ApiError && error.status === 401;
  const sessionEnded = signedOut && Boolean(user);
  const hasWorkspace = Boolean(user?.workspace || user?.workspaces?.length);

  useEffect(() => {
    if (signedOut) {
      replaceDocument(
        signInPath({ notice: sessionEnded ? "sessao-encerrada" : undefined, returnTo: "/criar-conta" }),
      );
    } else if (hasWorkspace) replaceDocument("/");
  }, [signedOut, sessionEnded, hasWorkspace]);

  return (
    <div className="space-y-6">
      <PageHeader
        title="Criar sua conta"
        description="É aqui que ficam seus clientes, imóveis e finanças. Se alguém ajuda você, dá para convidar depois."
      />
      {error && !signedOut && !user ? (
        <ErrorState
          description="Verifique sua conexão e tente novamente."
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      ) : (
        <WorkspaceForm
          key={user?.id}
          defaultName={user?.name ?? ""}
          disabled={!user || signedOut || hasWorkspace}
        />
      )}
      <div className="space-y-3 border-t pt-6">
        <p className="text-sm">
          Recebeu um convite? Abra o link do e-mail para entrar na conta de quem convidou você.
        </p>
        <SignOutButton onSignOut={signOut} />
      </div>
    </div>
  );
}

function WorkspaceForm({ defaultName, disabled }: { defaultName: string; disabled: boolean }) {
  const { mutateAsync, isPending, isSuccess, error } = useCreateWorkspace();
  const { clearErrors, control, formState, handleSubmit, register, setError, setValue } = useForm<z.infer<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { name: defaultName, document_type: "cpf", document: "" },
  });
  const { errors } = formState;
  const documentType = useWatch({ control, name: "document_type" });
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;
  const documentError = errors.document?.message;

  const submit = handleSubmit(async (values) => {
    try {
      await mutateAsync(values);
    } catch (failure) {
      if (!(failure instanceof ApiError)) return;
      if (failure.status === 409) return replaceDocument("/", { warning: "Você já participa de uma conta." });
      const refused = formFields.safeParse(failure.detail?.field);
      if (refused.success) setError(refused.data, { message: failure.detail?.message }, { shouldFocus: true });
      return;
    }
    replaceDocument(profilePath, "Conta criada. Agora complete seu perfil.");
  });

  return (
    <form noValidate method="post" onSubmit={submit}>
      <fieldset disabled={disabled} className="space-y-6">
        {error && !field && <FormAlert>{failureText(error)}</FormAlert>}
        <FormField label="Nome da conta" help="Pode ser seu nome profissional." error={errors.name?.message}>
          {(props) => <Input {...props} {...register("name")} autoComplete="off" className="md:h-11" />}
        </FormField>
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
                setValue("document", "");
                clearErrors("document");
              }}
            />
          )}
        />
        <FormField
          label={documentLabels[documentType]}
          help="Usamos o documento para identificar o titular e evitar contas repetidas. Ele é privado e não aparece nos anúncios."
          error={
            documentError?.endsWith(supportText) ? (
              <>
                {documentError.slice(0, -supportText.length)}
                <SupportContact />
              </>
            ) : (
              documentError
            )
          }
        >
          {(props) => (
            <DocumentField {...props} {...register("document")} documentType={documentType} className="md:h-11" />
          )}
        </FormField>
        <SubmitButton pending={isPending || isSuccess} pendingLabel="Criando…">
          Criar conta
        </SubmitButton>
      </fieldset>
    </form>
  );
}
