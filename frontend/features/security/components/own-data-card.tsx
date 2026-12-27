"use client";

import { toast } from "sonner";
import { formatDateTime } from "@/components/shared/date-time";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { SupportContact } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { brandName } from "@/lib/brand";
import { useCurrentUser } from "@/lib/session";
import { useDataCopy, useDownloadOwnData, useHasConversations } from "../api/use-own-data";
import { useTwoFactor } from "../api/use-two-factor";
import { IdentityForm, saveFile } from "./identity-form";
import { buttonClass } from "./inline-form";
import { OpenFormButton } from "./open-form-button";
import type { Forms } from "./security-page";
import { SecurityRow } from "./security-row";
import { focusOnPage, useFormFocus } from "./use-form-focus";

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
    <SecurityRow ref={headingRef} title="Baixar meus dados" isHeld={forms.open === "own-data"}>
      <p className="text-sm text-muted-foreground">
        Uma cópia do que o {brandName} guarda sobre <strong>você</strong>: cadastro, perfil, contas de que participa,
        aceites, sessões e atividade de segurança. É um arquivo .zip, com uma página para ler.
      </p>
      {forms.open === "own-data" ? (
        <OwnData conversationsLink={conversationsLink} onClose={close} />
      ) : (
        <OpenFormButton ref={triggerRef} forms={forms} form="own-data">
          Preparar o arquivo
        </OpenFormButton>
      )}
    </SecurityRow>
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
  return (
    <IdentityForm
      label="Baixar meus dados"
      submitLabel="Baixar arquivo"
      pendingLabel="Preparando…"
      asksForCode={asksForCode}
      send={useDownloadOwnData()}
      failure={downloadFailure}
      onDone={(file) => {
        saveFile(file, "meus-dados-imobflix.zip");
        toast.success("Arquivo baixado. Avisamos no seu e-mail.");
        onClose();
      }}
      onCancel={onClose}
    >
      <WhatIsLeftOut conversationsLink={conversationsLink} />
    </IdentityForm>
  );
}

function WhatIsLeftOut({ conversationsLink }: { conversationsLink: React.ReactNode }) {
  const { data: user } = useCurrentUser();
  const isOwner = user?.workspace?.role === "owner";
  // Until the new terms are accepted the account is not read, nor whether it has properties and conversations: "Suas conversas" is in /novos-termos.
  const cannotTell = Boolean(user?.pending_terms?.outdated && !user.workspace);
  const hasProperties = cannotTell || user?.properties_enabled;
  const hasConversations = useHasConversations();
  return (
    <div className="space-y-2 text-sm">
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
