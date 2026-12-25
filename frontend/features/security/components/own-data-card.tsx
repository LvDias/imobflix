"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { formatDateTime } from "@/components/shared/date-time";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { brandName } from "@/lib/brand";
import { useCurrentUser } from "@/lib/session";
import { useDataCopy, useDownloadOwnData, useHasConversations } from "../api/use-own-data";
import { useTwoFactor } from "../api/use-two-factor";
import { currentPasswordSchema, refusedField, secondStepSchemas } from "./fields";
import { buttonClass, InlineForm } from "./inline-form";
import { SecondStepField, type CodeKind } from "./second-step-field";
import type { Forms } from "./security-page";
import { focusOnPage, isUnderDialog, useFormFocus } from "./use-form-focus";

const revokeAfterMs = 40_000;
const passwordOnlySchema = z.object({ current_password: currentPasswordSchema, code: z.string() });

function save(file: Blob) {
  const url = URL.createObjectURL(file);
  const link = document.createElement("a");
  link.href = url;
  link.download = "meus-dados-imobflix.zip";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), revokeAfterMs);
}

function downloadFailure(error: Error) {
  // The API counts the copy before the file arrives, so without an answer nobody knows.
  if (!(error instanceof ApiError)) {
    return "O arquivo não chegou. Tente de novo. Esta tentativa pode contar no limite de 3 por dia.";
  }
  return error.status < 500 ? failureText(error) : "Não foi possível preparar o arquivo. Tente de novo.";
}

export function OwnDataCard({ forms, conversationsLink }: { forms: Forms; conversationsLink: React.ReactNode }) {
  const { triggerRef, headingRef, close } = useFormFocus(forms);
  return (
    <Card className="gap-4 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Baixar meus dados
      </h2>
      <p className="text-sm text-muted-foreground">
        Uma cópia do que o {brandName} guarda sobre <strong>você</strong>: cadastro, perfil, contas de que participa,
        aceites, sessões e atividade de segurança. É um arquivo .zip, com uma página para ler.
      </p>
      {forms.open === "own-data" ? (
        <OwnData conversationsLink={conversationsLink} onClose={close} />
      ) : (
        <div>
          <Button
            ref={triggerRef}
            variant="outline"
            className={buttonClass}
            disabled={forms.locked}
            onClick={() => forms.show("own-data")}
          >
            Baixar meus dados
          </Button>
        </div>
      )}
    </Card>
  );
}

type FormProps = { conversationsLink: React.ReactNode; onClose: () => void };

function OwnData({ conversationsLink, onClose }: FormProps) {
  const copy = useDataCopy();
  const twoFactor = useTwoFactor();
  if (copy.data?.available_at) {
    return (
      <div ref={focusOnPage} tabIndex={-1} className="space-y-4">
        <p className="text-sm">
          <strong>Disponível a partir de {formatDateTime(copy.data.available_at)}.</strong> Sua senha, e-mail ou celular
          mudou há pouco, e esperamos um dia para proteger os seus dados.
        </p>
        <Button variant="outline" className={buttonClass} onClick={onClose}>
          Fechar
        </Button>
      </div>
    );
  }
  if (copy.data && twoFactor.data) {
    return (
      <OwnDataForm asksForCode={twoFactor.data.enabled} conversationsLink={conversationsLink} onClose={onClose} />
    );
  }
  if (copy.isFetching || twoFactor.isFetching) {
    return (
      <div ref={focusOnPage} tabIndex={-1} aria-busy="true" className="space-y-3">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-11 w-full" />
      </div>
    );
  }
  return (
    <ErrorState
      ref={focusOnPage}
      description="Não foi possível abrir o pedido do arquivo."
      onRetry={() => {
        if (!copy.data) void copy.refetch();
        if (!twoFactor.data) void twoFactor.refetch();
      }}
    />
  );
}

function OwnDataForm({ asksForCode, conversationsLink, onClose }: FormProps & { asksForCode: boolean }) {
  const descriptionId = useId();
  const [kind, setKind] = useState<CodeKind>("app");
  const { mutateAsync, error, isPending } = useDownloadOwnData();
  const { clearErrors, control, formState, handleSubmit, register, setError, setValue } = useForm({
    resolver: zodResolver(asksForCode ? secondStepSchemas[kind] : passwordOnlySchema),
    defaultValues: { current_password: "", code: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  const submit = handleSubmit(async (values) => {
    try {
      save(await mutateAsync(values));
      toast.success("Arquivo baixado. Avisamos no seu e-mail.");
      onClose();
    } catch (failure) {
      const refused = refusedField(failure);
      if (refused?.field === "current_password") {
        setError("current_password", { message: refused.message }, { shouldFocus: !isUnderDialog() });
      }
    }
  });

  return (
    <InlineForm
      alert={error && !refusedField(error) && downloadFailure(error)}
      pending={isPending}
      submitLabel="Baixar arquivo"
      pendingLabel="Preparando…"
      label="Baixar meus dados"
      describedBy={descriptionId}
      onSubmit={submit}
      onCancel={onClose}
    >
      <WhatIsLeftOut id={descriptionId} conversationsLink={conversationsLink} />
      <FormField label="Senha atual" error={formState.errors.current_password?.message}>
        {(field) => (
          <PasswordField
            {...field}
            {...register("current_password")}
            value={password}
            autoComplete="current-password"
          />
        )}
      </FormField>
      {asksForCode && (
        <SecondStepField
          kind={kind}
          error={formState.errors.code?.message}
          input={register("code")}
          onKind={(next) => {
            setValue("code", "");
            clearErrors("code");
            setKind(next);
          }}
        />
      )}
    </InlineForm>
  );
}

function WhatIsLeftOut({ id, conversationsLink }: { id: string; conversationsLink: React.ReactNode }) {
  const { data: user } = useCurrentUser();
  const isOwner = user?.workspace?.role === "owner";
  // Until the new terms are accepted the account is not read, nor whether it has properties and conversations: "Suas conversas" is in /novos-termos.
  const cannotTell = Boolean(user?.pending_terms?.outdated && !user.workspace);
  const hasProperties = cannotTell || user?.properties_enabled;
  const hasConversations = useHasConversations();
  return (
    <div id={id} className="space-y-2 text-sm">
      <p>
        <strong>Não inclui</strong> clientes, negócios{hasProperties && ", imóveis"} e finanças. Para os dados de um
        cliente, {user?.pending_terms?.outdated && "aceite a versão nova dos Termos e "}use Exportar dados na ficha dele.
      </p>
      {isOwner && (
        <p>
          Para uma cópia da conta inteira, <SupportContact inSentence />
        </p>
      )}
      {hasConversations && (
        <p>As conversas da Ajuda com IA não vão, porque têm dados de clientes. {conversationsLink}.</p>
      )}
      {cannotTell && <p>Se você usa a Ajuda com IA, as conversas não vão neste arquivo.</p>}
      <p>O arquivo tem CPF, dados bancários e Pix. Guarde em um lugar seguro.</p>
    </div>
  );
}
