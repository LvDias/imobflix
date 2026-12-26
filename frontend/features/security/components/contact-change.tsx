"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { afterResend, codeFailure, inFirstStep } from "@/components/shared/code-doubt";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { formatPhone, PhoneField } from "@/components/shared/phone-field";
import { ResendButton } from "@/components/shared/resend-button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import {
  useConfirmContactChange,
  useResendContactCode,
  useStartContactChange,
  type Channel,
} from "../api/use-security";
import { addressSchemas, codeSchema, currentPasswordSchema, refusedField } from "./fields";
import { InlineForm } from "./inline-form";
import type { Forms } from "./security-page";
import { isUnderDialog, useWaitsFor } from "./use-form-focus";

const copy = {
  email: {
    address: "Novo e-mail",
    code: "Código do e-mail",
    autoComplete: "off",
    sendFailed: "Não conseguimos enviar o código agora. Tente de novo em alguns minutos.",
    waits: "Antes, confirme o código do e-mail ou cancele.",
    changed: "E-mail alterado.",
    done: "o e-mail foi alterado",
  },
  phone: {
    address: "Novo celular com DDD",
    code: "Código do celular",
    autoComplete: "one-time-code",
    sendFailed: "Não conseguimos enviar pelo WhatsApp. Confira se o número tem WhatsApp e tente de novo.",
    waits: "Antes, confirme o código do celular ou cancele.",
    changed: "Celular alterado.",
    done: "o celular foi alterado",
  },
};

const startAgain = "Esta alteração não está mais aberta. Confira o valor atual e, se precisar, comece de novo.";

type Problem = { address?: string; alert?: string };
type Pending = { address: string; resendAt: number; alert?: string };

const errorCode = (error: unknown) => (error instanceof ApiError ? error.detail?.code : undefined);
const isStatus = (error: unknown, status: number) => error instanceof ApiError && error.status === status;
const resendTime = (iso?: string | null) => (iso ? Date.parse(iso) : 0);

function sendingText(channel: Channel, error: Error, next: string) {
  if (isStatus(error, 502)) return copy[channel].sendFailed;
  if (errorCode(error) === "daily_limit_reached") {
    return "Você atingiu o limite de códigos de hoje. Tente de novo amanhã.";
  }
  return codeFailure(error, next);
}

export function ContactChange({
  channel,
  forms,
  onCancel,
  onChanged,
}: {
  channel: Channel;
  forms: Forms;
  onCancel: () => void;
  onChanged: () => void;
}) {
  const [pending, setPending] = useState<Pending | null>(null);
  const [problem, setProblem] = useState<Problem>({});
  useWaitsFor(forms, pending !== null && copy[channel].waits);

  if (!pending) return <AddressForm channel={channel} problem={problem} onSent={setPending} onCancel={onCancel} />;
  return (
    <CodeForm
      channel={channel}
      pending={pending}
      onResent={setPending}
      onRestart={(next) => {
        setProblem(next);
        setPending(null);
      }}
      onCancel={onCancel}
      onChanged={onChanged}
    />
  );
}

function AddressForm({
  channel,
  problem,
  onSent,
  onCancel,
}: {
  channel: Channel;
  problem: Problem;
  onSent: (pending: Pending) => void;
  onCancel: () => void;
}) {
  const { mutateAsync, error, isPending } = useStartContactChange(channel);
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(z.object({ address: addressSchemas[channel], current_password: currentPasswordSchema })),
    defaultValues: { address: "", current_password: "" },
  });
  const password = useWatch({ control, name: "current_password" });
  const earlier = formState.isSubmitted || error ? {} : problem;

  const submit = handleSubmit(async (values) => {
    try {
      const change = await mutateAsync(values);
      onSent({ address: change.address, resendAt: resendTime(change.resend_available_at) });
    } catch (failure) {
      if (!(failure instanceof ApiError)) return;
      if (failure.status === 502 || errorCode(failure) === "sending_unavailable") {
        onSent({ address: values.address, resendAt: 0, alert: sendingText(channel, failure, inFirstStep) });
        return;
      }
      const refused = refusedField(failure);
      if (refused) {
        const name = refused.field === "current_password" ? "current_password" : "address";
        setError(name, { message: refused.message }, { shouldFocus: !isUnderDialog() });
      }
    }
  });

  return (
    <InlineForm
      alert={earlier.alert ?? (error && !refusedField(error) && sendingText(channel, error, inFirstStep))}
      pending={isPending}
      submitLabel="Enviar código"
      pendingLabel="Enviando…"
      onSubmit={submit}
      onCancel={onCancel}
    >
      <p className="text-sm text-muted-foreground">O atual continua valendo até você confirmar o novo.</p>
      <FormField
        label={copy[channel].address}
        help={channel === "phone" ? "O número precisa ter WhatsApp." : undefined}
        error={formState.errors.address?.message ?? earlier.address}
      >
        {(field) =>
          channel === "phone" ? (
            <PhoneField {...field} {...register("address")} className="md:h-11" />
          ) : (
            <Input
              {...field}
              {...register("address")}
              type="email"
              autoComplete="email"
              autoCapitalize="none"
              spellCheck={false}
              className="md:h-11"
            />
          )
        }
      </FormField>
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
    </InlineForm>
  );
}

function CodeForm({
  channel,
  pending,
  onResent,
  onRestart,
  onCancel,
  onChanged,
}: {
  channel: Channel;
  pending: Pending;
  onResent: (pending: Pending) => void;
  onRestart: (problem: Problem) => void;
  onCancel: () => void;
  onChanged: () => void;
}) {
  const confirm = useConfirmContactChange(channel);
  const resend = useResendContactCode(channel);
  const [alert, setAlert] = useState(pending.alert);
  const [dailyLimit, setDailyLimit] = useState(false);
  const { formState, handleSubmit, register, reset, setError, setFocus } = useForm({
    resolver: zodResolver(z.object({ code: codeSchema })),
    defaultValues: { code: "" },
  });
  const busy = confirm.isPending || resend.isPending;

  const submit = handleSubmit(async ({ code }) => {
    if (busy) return;
    setAlert(undefined);
    resend.reset();
    try {
      await confirm.mutateAsync(code);
      toast.success(copy[channel].changed);
      onChanged();
    } catch (failure) {
      const refused = refusedField(failure);
      if (refused?.field === "code") {
        setError("code", { message: refused.message });
        if (!isUnderDialog()) setFocus("code", { shouldSelect: true });
      } else if (refused) onRestart({ address: refused.message });
      else if (isStatus(failure, 404)) onRestart({ alert: startAgain });
      else if (failure instanceof Error) {
        const doubt = maybeDone(failure, copy[channel].done, "confira o valor atual, aqui em Segurança, antes de repetir");
        setAlert(isUnconfirmed(failure) ? doubt : failureText(failure));
      }
    }
  });

  async function sendAgain() {
    if (busy) return;
    setAlert(undefined);
    try {
      const change = await resend.mutateAsync();
      reset();
      onResent({ address: change.address, resendAt: resendTime(change.resend_available_at) });
    } catch (failure) {
      if (isStatus(failure, 404)) onRestart({ alert: startAgain });
      else if (failure instanceof Error) {
        setAlert(sendingText(channel, failure, afterResend));
        setDailyLimit(errorCode(failure) === "daily_limit_reached");
      }
    }
  }

  return (
    <InlineForm
      alert={alert}
      pending={confirm.isPending}
      submitLabel="Confirmar"
      pendingLabel="Confirmando…"
      secondary={!dailyLimit && <ResendButton availableAt={pending.resendAt} onResend={sendAgain} className="md:h-9" />}
      onSubmit={submit}
      onCancel={onCancel}
    >
      <p className="text-sm wrap-anywhere">
        {channel === "phone" ? (
          <>
            {pending.alert ? "Novo celular: " : "Código enviado por WhatsApp para "}
            <span className="whitespace-nowrap">{formatPhone(pending.address)}</span>.
          </>
        ) : (
          <>
            Novo e-mail: {pending.address}
            {!pending.alert && (
              <span className="block">Se este e-mail puder ser usado, o código chega em alguns minutos.</span>
            )}
          </>
        )}
      </p>
      <FormField label={copy[channel].code} error={formState.errors.code?.message}>
        {(field) => <CodeField {...field} {...register("code")} autoComplete={copy[channel].autoComplete} />}
      </FormField>
      <p role="status" className="text-sm empty:sr-only">
        {resend.isPending && "Enviando código…"}
        {resend.isSuccess && "Novo código enviado. O anterior não vale mais."}
      </p>
    </InlineForm>
  );
}
