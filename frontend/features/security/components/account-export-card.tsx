"use client";

import { toast } from "sonner";
import { formatDateTime } from "@/components/shared/date-time";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { SupportContact } from "@/components/shared/support-contact";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import {
  useAccountExport,
  useDownloadAccountExport,
  useRequestAccountExport,
  type AccountExport,
} from "../api/use-account-export";
import { useTwoFactor } from "../api/use-two-factor";
import { IdentityForm, saveFile } from "./identity-form";
import { OpenFormButton } from "./open-form-button";
import type { Forms } from "./security-page";
import { SecurityRow } from "./security-row";
import { useFormFocus } from "./use-form-focus";

const requestFailure = (error: Error) =>
  error instanceof ApiError
    ? failureText(error)
    : maybeDone(error, "o pedido foi feito", "toque em Cancelar para ver a situação antes de repetir");

const downloadFailure = (error: Error) =>
  error instanceof ApiError ? failureText(error) : "O arquivo não chegou. Tente de novo.";

export function AccountExportCard({ forms }: { forms: Forms }) {
  const { triggerRef, headingRef, close } = useFormFocus(forms);
  const isHeld = forms.open === "account-export" || forms.open === "account-export-download";
  return (
    <SecurityRow ref={headingRef} title="Baixar clientes e negócios" isHeld={isHeld}>
      <p className="text-sm text-muted-foreground">
        Um arquivo .zip com as planilhas de clientes e negócios desta conta. Fica pronto em alguns minutos e vale por 24
        horas.
      </p>
      <Situation forms={forms} triggerRef={triggerRef} onClose={close} />
    </SecurityRow>
  );
}

type SituationProps = { forms: Forms; triggerRef: React.Ref<HTMLButtonElement>; onClose: () => void };

function Situation({ forms, triggerRef, onClose }: SituationProps) {
  const accountExport = useAccountExport();
  const twoFactor = useTwoFactor();
  if (!accountExport.data || !twoFactor.data) {
    if (accountExport.isFetching || twoFactor.isFetching) {
      return (
        <div aria-busy="true">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-11 w-full" />
        </div>
      );
    }
    return (
      <ErrorState
        description="Não foi possível abrir o pedido do arquivo."
        onRetry={() => {
          if (!accountExport.data) void accountExport.refetch();
          if (!twoFactor.data) void twoFactor.refetch();
        }}
      />
    );
  }
  const asksForCode = twoFactor.data.enabled;
  if (forms.open === "account-export") return <RequestForm asksForCode={asksForCode} onClose={onClose} />;
  if (forms.open === "account-export-download") return <DownloadForm asksForCode={asksForCode} onClose={onClose} />;

  const { available_at: availableAt, file } = accountExport.data;
  const isReady = file?.status === "ready";
  return (
    <div className="space-y-4">
      <div role="status" className="text-sm">
        <FileStatus file={file} />
      </div>
      {availableAt ? (
        <p className="text-sm">
          <strong>Disponível a partir de {formatDateTime(availableAt)}.</strong> Sua senha, e-mail ou celular mudou há
          pouco, e esperamos um dia para proteger os seus dados.
        </p>
      ) : (
        <div className="flex flex-col gap-2 md:flex-row">
          {isReady && (
            <OpenFormButton ref={triggerRef} forms={forms} form="account-export-download">
              Baixar o arquivo
            </OpenFormButton>
          )}
          {file?.status !== "preparing" && file?.status !== "too_large" && (
            <OpenFormButton ref={isReady ? undefined : triggerRef} forms={forms} form="account-export">
              {file ? "Pedir outro" : "Pedir o arquivo"}
            </OpenFormButton>
          )}
        </div>
      )}
    </div>
  );
}

function FileStatus({ file }: { file: AccountExport["file"] }) {
  switch (file?.status) {
    case "preparing":
      return "Estamos preparando o arquivo. Você pode sair desta página e voltar depois.";
    case "ready":
      return file.expires_at && `Pronto. Disponível até ${formatDateTime(file.expires_at)}.`;
    case "failed":
      return "Não foi possível preparar o arquivo. Peça outro.";
    case "too_large":
      return (
        <>
          Seus clientes e negócios não cabem em um arquivo só. <SupportContact />
        </>
      );
    case "gone":
      return "Este arquivo não existe mais. Peça outro.";
    default:
      return null;
  }
}

type FormProps = { asksForCode: boolean; onClose: () => void };

function RequestForm({ asksForCode, onClose }: FormProps) {
  return (
    <IdentityForm
      label="Pedir o arquivo"
      submitLabel="Pedir o arquivo"
      pendingLabel="Pedindo…"
      asksForCode={asksForCode}
      send={useRequestAccountExport()}
      failure={requestFailure}
      onDone={() => {
        toast.success("Pedido feito. Avisamos no seu e-mail.");
        onClose();
      }}
      onCancel={onClose}
    >
      <WhatIsLeftOut />
    </IdentityForm>
  );
}

function DownloadForm({ asksForCode, onClose }: FormProps) {
  return (
    <IdentityForm
      label="Baixar o arquivo"
      submitLabel="Baixar o arquivo"
      pendingLabel="Baixando…"
      asksForCode={asksForCode}
      send={useDownloadAccountExport()}
      failure={downloadFailure}
      onDone={(file) => {
        saveFile(file, "clientes-e-negocios-imobflix.zip");
        toast.success("Arquivo baixado.");
        onClose();
      }}
      onCancel={onClose}
    >
      <WhatIsLeftOut />
    </IdentityForm>
  );
}

function WhatIsLeftOut() {
  return (
    <div className="space-y-2 text-sm">
      <p>
        <strong>Não inclui</strong> imóveis, finanças, arquivos, fotos, histórico, follow-ups, visitas e propostas. O
        LEIA-ME.txt do arquivo tem a lista completa. CPF, CNPJ e RG vão com só os 2 últimos caracteres. Quem pediu para
        ser apagado também fica de fora.
      </p>
      <p>
        O arquivo tem dados pessoais dos seus clientes. Guarde em um lugar seguro e apague quando não precisar mais.
      </p>
    </div>
  );
}
