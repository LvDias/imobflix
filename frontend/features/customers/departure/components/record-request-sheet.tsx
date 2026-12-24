"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { RadioField } from "@/components/shared/radio-field";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Textarea } from "@/components/ui/textarea";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { text } from "@/features/customers/shared/schemas/text";
import { recordCustomerRequest, type FoundCustomer } from "../api/use-record";
import { UnsureFailure } from "./unsure-failure";

const unsureOf = (kind: string) =>
  `Não deu para confirmar se o pedido foi registrado. ${
    kind === "erasure"
      ? "Procure o número de novo: se o cliente não aparecer, o pedido foi registrado."
      : "Pode enviar de novo com as mesmas palavras: o pedido não se repete."
  }`;

type Props = { customer: FoundCustomer; intro: string; onDone: () => void };

const schema = z
  .object({ kind: z.enum(["", "correction", "erasure"]), note: text(500), current_password: z.string() })
  .superRefine(({ kind, note, current_password }, context) => {
    const refuse = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
    if (!kind) refuse("kind", "Escolha o que a pessoa pediu.");
    if (kind === "correction" && !note) refuse("note", "Diga o que corrigir.");
    if (kind === "erasure" && !current_password) refuse("current_password", requiredField);
  });

export function RecordRequestSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title="Registrar pedido" startsAtTitle {...sheet}>
      <RecordRequestForm {...props} />
    </FormSheet>
  );
}

function RecordRequestForm({ customer, intro, onDone }: Props) {
  const id = useId();
  // The words are of what was sent, also after another choice.
  const [failure, setFailure] = useState<{ error: Error; unsure: string }>();
  const form = useForm<z.input<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { kind: "", note: "", current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [kind, password] = useWatch({ control: form.control, name: ["kind", "current_password"] });
  const isLate = useLateFailure(unsureOf(kind));
  const broker = customer.broker_name ?? "o corretor";
  const erases = kind === "erasure";

  const submit = form.handleSubmit(async ({ kind, note, current_password }) => {
    if (!kind) return;
    setFailure(undefined);
    try {
      await recordCustomerRequest(customer, kind === "erasure" ? { kind, current_password } : { kind, note });
    } catch (error) {
      if (isLate(error)) return;
      form.setValue("current_password", "");
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure({ error, unsure: unsureOf(kind) });
      return;
    }
    // Closed meanwhile: the page may show another search, so only the notice says it.
    if (document.getElementById(id)) onDone();
    else toast.success("Pedido registrado.");
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <UnsureFailure {...failure} />}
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
          help={`Não escreva o dado novo: ${broker} fala com o cliente.`}
          error={errors.note?.message}
        >
          {(control) => <Textarea {...control} {...form.register("note")} rows={4} readOnly={isSubmitting} />}
        </FormField>
      )}
      {erases && (
        <>
          <p id={`${id}-effect`} className="text-sm">
            A cópia que ficou na imobiliária é apagada, menos o que um negócio fechado exige.{" "}
            <strong className="font-semibold">Não dá para desfazer.</strong> O corretor também recebe o pedido, sobre a
            cópia dele.
          </p>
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
        </>
      )}
      <FormSheetFooter
        destructive={erases}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel="Registrando…"
        describedBy={erases ? `${id}-effect` : undefined}
      >
        Registrar pedido
      </FormSheetFooter>
    </form>
  );
}
