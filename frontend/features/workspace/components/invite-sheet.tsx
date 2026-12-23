"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import type { AccountKind } from "@/components/shared/account-kind";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useInvite } from "../api/use-people";
import { ActionFailure } from "./action-failure";
import { assignableRoles, roleOptions } from "./roles";

const schema = z.object({
  email: z
    .string()
    .trim()
    .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, "Informe um e-mail válido, como nome@exemplo.com."),
  role: z.enum(assignableRoles, "Escolha um papel."),
});

const formFields = schema.keyof();
const alreadyInvited = "Já existe um convite pendente para este e-mail.";

type InviteProps = { kind: AccountKind; isOwner: boolean };

export function InviteSheet(props: InviteProps) {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet
      trigger={<Button className="h-11 md:h-9">Convidar pessoa</Button>}
      title="Convidar pessoa"
      description="O convite vale por 7 dias."
      open={open}
      onOpenChange={setOpen}
    >
      <InviteForm {...props} onDone={() => setOpen(false)} />
    </FormSheet>
  );
}

function InviteForm({ kind, isOwner, onDone }: InviteProps & { onDone: () => void }) {
  const { mutateAsync, isPending, isSuccess, error } = useInvite();
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { email: "" },
  });
  const { errors } = formState;
  const saidLate = useLateFailure();
  const formRef = useRef<HTMLFormElement>(null);
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;

  const submit = (event: React.FormEvent) => handleSubmit(async (values) => {
    try {
      await mutateAsync(values);
    } catch (failure) {
      if (saidLate(failure)) return;
      const detail = failure instanceof ApiError ? failure.detail : undefined;
      const refused = formFields.safeParse(detail?.field);
      const hint = detail?.message === alreadyInvited ? " Use “Reenviar” na lista de convites." : "";
      if (refused.success) setError(refused.data, { message: `${detail?.message}${hint}` }, { shouldFocus: true });
      return;
    }
    toast.success(`Convite enviado para ${values.email}.`);
    // A late answer must not close a sheet opened after this one was discarded.
    if (formRef.current) onDone();
  })(event);

  return (
    <form ref={formRef} noValidate method="post" onSubmit={(event) => void submit(event)} className="space-y-6">
      {error && !field && <ActionFailure error={error} onReload={onDone} />}
      <FormField label="E-mail" error={errors.email?.message}>
        {(props) => (
          <Input
            {...props}
            {...register("email")}
            type="email"
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            className="md:h-11"
          />
        )}
      </FormField>
      <Controller
        control={control}
        name="role"
        render={({ field: { value = "", onChange, ...props } }) => (
          <RadioField
            {...props}
            value={value}
            legend="Papel"
            options={roleOptions(kind, isOwner)}
            error={errors.role?.message}
            onValueChange={onChange}
          />
        )}
      />
      <FormSheetFooter dirty={formState.isDirty} pending={isPending || isSuccess} pendingLabel="Enviando…">
        Enviar convite
      </FormSheetFooter>
    </form>
  );
}
