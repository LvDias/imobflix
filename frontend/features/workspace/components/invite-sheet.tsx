"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import type { AccountKind } from "@/components/shared/account-kind";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { lastingNotice, leavesWithAccess } from "@/components/shared/lasting-notice";
import { RadioField } from "@/components/shared/radio-field";
import { mayBeSaved } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { isEmailNotSent, useInvite } from "../api/use-people";
import { ActionFailure } from "./action-failure";
import { assignableRoles, roleOptions } from "./roles";

// Among the roles, because it is one or the other: who creates an account of their own takes no part in this one.
const ownAccount = {
  value: "own_account",
  label: "Criar a própria conta",
  description: "Não entra nesta conta e não vê nada dela. Você também não vê a conta que a pessoa criar.",
} as const;

const ownAccountClosed =
  "“Criar a própria conta” não aparece porque o cadastro está fechado e só algumas contas podem fazer esse convite.";

const schema = z.object({
  email: z
    .string()
    .trim()
    .regex(/^[^\s@]+@[^\s@]+\.[^\s@]+$/, "Informe um e-mail válido, como nome@exemplo.com."),
  role: z.enum([...assignableRoles, ownAccount.value], "Escolha um papel."),
});

const formFields = schema.keyof();
const alreadyInvited = "Já existe um convite pendente para este e-mail.";

// Repeating sends nothing twice: the API refuses an invitation that is pending.
const sendAgain = "toque de novo em Enviar convite: se ele já existir, a tela avisa";
const maybeInvitedLate = mayBeSaved("Convidar pessoa", "Confira nos convites pendentes antes de repetir.");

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
  const isClosed = Boolean(useCurrentUser().data?.own_account_invitations_closed);
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(schema),
    defaultValues: { email: "" },
  });
  const { errors } = formState;
  const saidLate = useLateFailure();
  const placeOf = useSheetPlace();
  const field = error instanceof ApiError ? formFields.safeParse(error.detail?.field).data : undefined;

  const submit = (event: React.FormEvent) => handleSubmit(async (values) => {
    try {
      const { email, role } = values;
      await mutateAsync(role === ownAccount.value ? { email, kind: ownAccount.value } : { email, kind: "member", role });
    } catch (failure) {
      if (saidLate(failure, isEmailNotSent(failure) ? false : maybeInvitedLate)) return;
      const detail = failure instanceof ApiError ? failure.detail : undefined;
      const refused = formFields.safeParse(detail?.field);
      const hint = detail?.message === alreadyInvited ? " Use “Reenviar” na lista de convites." : "";
      if (refused.success) setError(refused.data, { message: `${detail?.message}${hint}` }, { shouldFocus: true });
      return;
    }
    const invited = `Convite enviado para ${values.email}.`;
    if (values.role === ownAccount.value) {
      leavesWithAccess(toast.success(`${invited} Avise a pessoa: o e-mail não diz quem convidou.`, lastingNotice));
    } else leavesWithAccess(toast.success(invited));
    // A late answer must not close a sheet opened after this one was discarded.
    if (placeOf() !== "closed") onDone();
  })(event);

  return (
    <form noValidate method="post" onSubmit={(event) => void submit(event)} className="space-y-6">
      {error && !field && (
        <ActionFailure
          error={error}
          unconfirmed={isEmailNotSent(error) ? undefined : maybeDone(error, "o convite foi enviado", sendAgain)}
          onReload={onDone}
        />
      )}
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
            help={kind === "individual" && isClosed ? ownAccountClosed : undefined}
            options={kind === "agency" || isClosed ? roleOptions(kind, isOwner) : [...roleOptions(kind, isOwner), ownAccount]}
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
