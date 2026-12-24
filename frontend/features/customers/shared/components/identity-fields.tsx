"use client";

import { useFormContext } from "react-hook-form";
import { DocumentField } from "@/components/shared/document-field";
import { documentLabels, type DocumentType } from "@/components/shared/document-number";
import { FormField } from "@/components/shared/form-field";
import { MaskedValue, SensitiveField } from "@/components/shared/sensitive-field";
import { Input } from "@/components/ui/input";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import type { IdentityValues } from "../schemas/identity";

type Masked = components["schemas"]["MaskedDto"];
type SavedValue = { recordId: string; saved: Masked | null | undefined; reveal: () => Promise<string> };

export function tooManyReveals(retryAfterSeconds?: number) {
  if (!retryAfterSeconds) return "Você consultou muitos documentos. Aguarde um pouco e tente de novo.";
  const minutes = Math.ceil(retryAfterSeconds / 60);
  return `Você consultou muitos documentos. Tente de novo em ${minutes} ${minutes === 1 ? "minuto" : "minutos"}.`;
}

export const documentLocked = "Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ.";

const useCan = (permission: string) => useCurrentUser().data?.workspace?.permissions.includes(permission) ?? false;

export const useCanSeeDocuments = () => useCan("customer:document");
export const useCanManagePrivacy = () => useCan("customer:manage");

function PersonalNumberField({
  name,
  label,
  recordId,
  saved,
  reveal,
  locked,
  children,
}: SavedValue & {
  locked?: boolean;
  name: "document" | "rg";
  label: string;
  children: (autoFocus: boolean) => React.ReactNode;
}) {
  const allowed = useCanSeeDocuments();
  const { clearErrors, setValue, watch } = useFormContext<IdentityValues>();

  function change(value: string | null) {
    setValue(name, value, { shouldDirty: true });
    clearErrors(name);
  }

  if (!allowed || (locked && !saved)) {
    return (
      <div className="space-y-1">
        <p className="text-sm font-semibold">{label}</p>
        <p className="tabular-nums">
          {saved ? <MaskedValue saved={saved} /> : <span className="text-muted-foreground">Não informado</span>}
        </p>
        <p className="text-sm text-muted-foreground">
          {allowed ? documentLocked : "Você não tem acesso aos documentos."}
        </p>
      </div>
    );
  }
  return (
    <SensitiveField
      recordId={recordId}
      name={name}
      label={label}
      saved={saved}
      reveal={reveal}
      tooManyReveals={tooManyReveals}
      editing={!locked && watch(name) !== null}
      onEdit={locked ? undefined : () => change("")}
      help={locked ? documentLocked : undefined}
      onCancel={() => change(null)}
    >
      {children}
    </SensitiveField>
  );
}

export function TaxDocumentField({
  documentType,
  error,
  ...saved
}: SavedValue & { documentType: DocumentType; error?: React.ReactNode; locked?: boolean }) {
  const { formState, register } = useFormContext<IdentityValues>();
  const label = documentLabels[documentType];
  return (
    <PersonalNumberField {...saved} name="document" label={label}>
      {(autoFocus) => (
        <FormField label={label} error={error ?? formState.errors.document?.message}>
          {(control) => (
            <DocumentField {...control} {...register("document")} documentType={documentType} autoFocus={autoFocus} />
          )}
        </FormField>
      )}
    </PersonalNumberField>
  );
}

export function RgField(saved: SavedValue) {
  const { formState, register } = useFormContext<IdentityValues>();
  return (
    <PersonalNumberField {...saved} name="rg" label="RG">
      {(autoFocus) => (
        <FormField label="RG" error={formState.errors.rg?.message}>
          {(control) => (
            <Input
              {...control}
              {...register("rg")}
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              autoFocus={autoFocus}
            />
          )}
        </FormField>
      )}
    </PersonalNumberField>
  );
}

export function RgIssuerField() {
  const { formState, register } = useFormContext<IdentityValues>();
  return (
    <FormField label="Órgão emissor" help="Exemplo: SSP-GO." error={formState.errors.rg_issuer?.message}>
      {(control) => <Input {...control} {...register("rg_issuer")} autoComplete="off" />}
    </FormField>
  );
}
