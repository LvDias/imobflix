"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useLayoutEffect, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { RadioField } from "@/components/shared/radio-field";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import { erasedIds } from "@/features/customers/shared/api/use-erasures";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { erasedPropertiesParts, useShownItems } from "@/features/customers/shared/components/use-shown-items";
import { WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import type { NewCustomerRequest } from "../api/use-record";
import { UnsureFailure } from "./unsure-failure";

export type RecordRequestProps = {
  contactId: string;
  intro: string;
  noteHelp: string;
  // What an erasure does at once. Then it asks for the password.
  erases?: React.ReactNode;
  // What recording an erasure changes for who records it, when no password is asked for.
  erasureNotice?: string;
  // What to say when the answer is lost.
  unsureOf: (kind: string) => string;
  record: (body: NewCustomerRequest) => Promise<void>;
  onRefused?: () => unknown;
  onDone: (kind: NewCustomerRequest["kind"]) => void;
};

const schemaOf = (asksPassword: boolean) => z
  .object({ kind: z.enum(["", "correction", "erasure"]), note: text(500), current_password: z.string() })
  .superRefine(({ kind, note, current_password }, context) => {
    const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
    if (!kind) refuse("kind", "Escolha o que a pessoa pediu.");
    if (kind === "correction" && !note) refuse("note", "Diga o que corrigir.");
    if (asksPassword && kind === "erasure" && !current_password) refuse("current_password", requiredField);
  });

export function RecordRequestSheet({ sheet, ...props }: RecordRequestProps & { sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title="Registrar pedido" startsAtTitle {...sheet}>
      <RecordRequestForm {...props} />
    </FormSheet>
  );
}

function RecordRequestForm({ contactId, intro, noteHelp, erases: effect, erasureNotice, unsureOf, record, onRefused, onDone }: RecordRequestProps) {
  const id = useId();
  // The words are of what was sent, also after another choice.
  const [failure, setFailure] = useState<{ error: Error; unsure: string }>();
  const form = useForm<z.input<ReturnType<typeof schemaOf>>>({
    resolver: zodResolver(schemaOf(Boolean(effect))),
    defaultValues: { kind: "", note: "", current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [kind, password] = useWatch({ control: form.control, name: ["kind", "current_password"] });
  const isLate = useLateFailure(unsureOf(kind));
  const erases = Boolean(effect) && kind === "erasure";
  const { query, shown: items, isEmpty, notice, readWhatChanged } = useShownItems(contactId, erases);
  const said = kind === "erasure" && (effect ?? erasureNotice);

  // Who typed it had read the earlier list: no click confirms the new one before the password is typed again.
  const { setValue } = form;
  useLayoutEffect(() => {
    if (notice) setValue("current_password", "");
  }, [notice, setValue]);

  const submit = form.handleSubmit(async ({ kind, note, current_password }) => {
    if (!kind || (erases && !items)) return;
    setFailure(undefined);
    try {
      await record(kind === "correction" ? { kind, note } : { kind, ...(effect && items && { current_password, ...erasedIds(items) }) });
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) void onRefused?.();
      if (isLate(error)) return;
      form.setValue("current_password", "");
      if (erases && error instanceof ApiError && error.detail?.code === "conflict") return await readWhatChanged();
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure({ error, unsure: unsureOf(kind) });
      return;
    }
    // Closed meanwhile: the page may show another search, so only the notice says it.
    if (document.getElementById(id)) onDone(kind);
    else toast.success("Pedido registrado.");
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <UnsureFailure {...failure} />}
      {erases && notice && (
        <div key={notice.count} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{notice.text}</FormAlert>
        </div>
      )}
      <p className="text-sm wrap-anywhere">{intro}</p>
      <Controller
        control={form.control}
        name="kind"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="O que a pessoa pediu"
            options={[
              { value: "correction", label: "Corrigir dados" },
              { value: "erasure", label: "Apagar dados" },
            ]}
            onValueChange={(next) => {
              form.setValue("current_password", "");
              onChange(next);
            }}
            disabled={isSubmitting}
            error={errors.kind?.message}
          />
        )}
      />
      {kind === "correction" && (
        <FormField
          label="O que corrigir"
          help={noteHelp}
          error={errors.note?.message}
        >
          {(control) => <Textarea {...control} {...form.register("note")} rows={4} readOnly={isSubmitting} />}
        </FormField>
      )}
      {said && (
        <p id={`${id}-effect`} className="text-sm">
          {said}
        </p>
      )}
      {erases && items && !isEmpty && (
        <div className="space-y-4 text-sm wrap-anywhere">
          <WhatHappensToProperties id={`${id}-properties`} preview={items} />
        </div>
      )}
      {erases && !items && !query.isError && <LoadingRows rows={3} />}
      {erases && !items && query.isError && (
        <ErrorState
          description="Não foi possível carregar o que será apagado."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      )}
      {erases && items && (
        <FormField label="Senha atual" error={errors.current_password?.message}>
          {(control) => (
            <PasswordField
              {...control}
              {...form.register("current_password")}
              value={password}
              autoComplete="current-password"
              readOnly={isSubmitting}
            />
          )}
        </FormField>
      )}
      {(!erases || items) && <FormSheetFooter
        destructive={erases}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel="Registrando…"
        describedBy={said ? `${id}-effect ${erasedPropertiesParts(`${id}-properties`)}` : undefined}
      >
        {erases ? "Registrar e apagar" : "Registrar pedido"}
      </FormSheetFooter>}
    </form>
  );
}
