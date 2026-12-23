"use client";

import { useId, useState } from "react";
import { FormProvider, type FieldValues, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import type { DataBlock } from "@/features/customers/shared/api/use-ownership";
import { AskErasureButton, useAskErasure } from "@/features/customers/shared/components/ask-erasure";
import { ApiError } from "@/lib/api/client";
import { useContactWrites, type Contact, type ContactChange } from "../api/use-contacts";

export type SectionFormProps = { contact: Contact; onSaved: () => void; onReload: () => Promise<unknown> };

const addressParts = ["zip_code", "street", "number", "complement", "district", "city", "state"] as const;

// The refusal does not say which one it is about.
function emptiedBlocks(contact: Contact, change: ContactChange) {
  const single = (["document", "rg", "birth_date", "marital_status", "profession"] as const).filter(
    (name) => contact[name] && change[name] === null,
  );
  const noAddress = addressParts.some((name) => contact[name]) && addressParts.every((name) => change[name] === null);
  return noAddress ? [...single, "address" as const] : single;
}

export function SectionForm<Input extends FieldValues, Output>({
  form,
  contact,
  toChange,
  saveFirst,
  onRefused,
  onSaved,
  onReload,
  children,
}: SectionFormProps & {
  form: UseFormReturn<Input, unknown, Output>;
  toChange: (values: Output) => ContactChange;
  saveFirst?: (values: Output) => Promise<unknown>;
  onRefused?: (error: unknown) => Promise<void>;
  children: React.ReactNode;
}) {
  const { update, reload } = useContactWrites();
  const askErasure = useAskErasure();
  const [failure, setFailure] = useState<Error>();
  const [emptied, setEmptied] = useState<DataBlock[]>([]);
  const saidLate = useLateFailure();
  const { isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      await saveFirst?.(values);
      const change = toChange(values);
      setEmptied(emptiedBlocks(contact, change));
      await update(contact.id, contact.version, change);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void reload(contact.id).catch(() => {});
      await onRefused?.(error);
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    toast.success("Dados salvos.");
    onSaved();
  });

  return (
    <FormProvider {...form}>
      <form noValidate className="space-y-6" onSubmit={submit}>
        {failure && (
          <SaveFailure error={failure} onReload={onReload}>
            {askErasure && failure instanceof ApiError && failure.detail?.code === "refused" && (
              <div className="mt-2 flex flex-wrap gap-2 empty:hidden">
                {emptied.map((block) => {
                  const item = { contact, target: { block } };
                  return (
                    <AskErasureButton
                      key={block}
                      item={item}
                      onClick={() => {
                        onSaved();
                        askErasure(item, null);
                      }}
                    />
                  );
                })}
              </div>
            )}
          </SaveFailure>
        )}
        {children}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
      </form>
    </FormProvider>
  );
}

export function SectionSheet({
  title,
  contact,
  open,
  onOpenChange,
  onCloseAutoFocus,
  children,
}: {
  title: string;
  contact: Contact;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
  children: (props: SectionFormProps) => React.ReactNode;
}) {
  return (
    <FormSheet title={title} open={open} onOpenChange={onOpenChange} onCloseAutoFocus={onCloseAutoFocus}>
      <Snapshot contact={contact} onSaved={() => onOpenChange(false)}>
        {children}
      </Snapshot>
    </FormSheet>
  );
}

function Snapshot({
  contact,
  onSaved,
  children,
}: {
  contact: Contact;
  onSaved: () => void;
  children: (props: SectionFormProps) => React.ReactNode;
}) {
  const { reload } = useContactWrites();
  const [start, setStart] = useState({ contact, reloads: 0 });
  const id = useId();

  async function onReload() {
    const current = await reload(contact.id);
    if (current) setStart(({ reloads }) => ({ contact: current, reloads: reloads + 1 }));
  }

  // A save that ends after the sheet was discarded and opened again must not close the new one.
  function closeOwn() {
    if (document.getElementById(id)) onSaved();
  }

  return (
    <div key={start.reloads} id={id}>
      {children({ contact: start.contact, onSaved: closeOwn, onReload })}
    </div>
  );
}
