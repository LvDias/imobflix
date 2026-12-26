"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleCheck } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { afterResend, codeFailure, inFirstStep } from "@/components/shared/code-doubt";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { focusNext } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { requiredField } from "@/components/shared/messages";
import { formatPhone, PhoneField } from "@/components/shared/phone-field";
import { ResendButton } from "@/components/shared/resend-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import {
  useChannelAction,
  useRefreshSignUp,
  type Channel,
  type ChannelAction,
  type ChannelStatus,
} from "../api/use-sign-up";
import { phoneSchema } from "./phone-schema";

const copy = {
  email: {
    title: "E-mail",
    sentTo: "Código enviado para",
    label: "Código do e-mail",
    confirm: "Confirmar e-mail",
    confirmed: "E-mail confirmado",
    done: "o e-mail foi confirmado",
    autoComplete: "off",
    sendFailed: "Não conseguimos enviar o código agora. Tente de novo em alguns minutos.",
  },
  phone: {
    title: "Celular",
    sentTo: "Código enviado por WhatsApp para",
    label: "Código do celular",
    confirm: "Confirmar celular",
    confirmed: "Celular confirmado",
    done: "o celular foi confirmado",
    autoComplete: "one-time-code",
    sendFailed:
      "Não conseguimos enviar pelo WhatsApp. Confira se o número tem WhatsApp e tente de novo.",
  },
};

const blockTexts: Record<string, string | undefined> = {
  daily_limit_reached: "Você atingiu o limite de códigos de hoje. Tente de novo amanhã.",
  sending_unavailable: "O envio de códigos está indisponível no momento. Tente de novo mais tarde.",
};

const deadCodeTexts: Partial<Record<ChannelStatus["state"], string>> = {
  code_expired: "Este código expirou. Peça um novo.",
  code_blocked: "Código bloqueado por excesso de tentativas. Peça um novo.",
};

const codeSchema = z.object({
  code: z
    .string()
    .min(1, requiredField)
    .regex(/^\d{6}$/, "Digite os 6 números do código."),
});
const changeSchema = z.object({ phone: phoneSchema });

const focusFirstInput = (form: HTMLFormElement | null) => form?.querySelector("input")?.focus();

type Action = ReturnType<typeof useChannelAction>;

export function ChannelSection({
  channel,
  status,
  codeRef,
  onConfirmed,
}: {
  channel: Channel;
  status: ChannelStatus;
  codeRef: React.RefObject<HTMLInputElement | null>;
  onConfirmed: () => void;
}) {
  const text = copy[channel];
  const headingId = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const changeRef = useRef<HTMLButtonElement>(null);
  const [changing, setChanging] = useState(false);
  const refresh = useRefreshSignUp();
  const action = useChannelAction(channel);
  const { error: failure, status: progress, variables } = action;

  const detail = failure instanceof ApiError ? failure.detail : undefined;
  const confirmed = status.state === "confirmed";
  const inUse = status.state === "in_use" || (variables?.type === "confirm" && detail?.field === "phone");
  const block = status.resend_block ?? detail?.code ?? "";
  const address =
    channel === "phone" ? <span className="whitespace-nowrap">{formatPhone(status.address)}</span> : status.address;

  useEffect(() => {
    const settled = progress === "success" || progress === "error";
    if (settled) focusNext(null, headingRef.current);
  }, [progress]);

  const awaitingNewCode = action.isSuccess && variables?.type === "change" && !changing && !inUse;
  useEffect(() => {
    if (awaitingNewCode) codeRef.current?.focus();
  }, [awaitingNewCode, codeRef]);

  function alertText() {
    if (blockTexts[block]) return blockTexts[block];
    if (status.state === "send_failed" || detail?.code === "external_service_error") return text.sendFailed;
    if (!failure || detail?.field === "code" || detail?.field === "phone") return undefined;
    if (failure instanceof ApiError && (failure.status === 401 || failure.status === 409)) return undefined;
    if (variables?.type !== "confirm") return codeFailure(failure, variables?.type === "change" ? inFirstStep : afterResend);
    return isUnconfirmed(failure) ? maybeDone(failure, text.done, `toque de novo em ${text.confirm}`) : failureText(failure);
  }
  const alert = alertText();

  function notice() {
    if (action.isPending && variables?.type === "resend") return "Enviando código…";
    if (action.isSuccess && variables?.type !== "confirm") return "Novo código enviado. O anterior não vale mais.";
  }

  return (
    <section aria-labelledby={headingId} className="space-y-4">
      <div className="space-y-1">
        <h2 id={headingId} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          {text.title}
        </h2>
        <p className="text-sm wrap-anywhere">
          {status.state === "code_sent" ? (
            <>
              {text.sentTo} {address}.
            </>
          ) : (
            address
          )}
        </p>
        {channel === "phone" && !confirmed && (
          <p className="text-sm text-muted-foreground">O número precisa ter WhatsApp.</p>
        )}
      </div>
      {!confirmed && changing && (
        <ChangePhoneForm
          action={action}
          alert={alert}
          onCancel={() => {
            action.reset();
            flushSync(() => setChanging(false));
            changeRef.current?.focus();
          }}
          onSent={() => setChanging(false)}
          onReplacedWithoutCode={async () => {
            await refresh();
            flushSync(() => setChanging(false));
            headingRef.current?.focus();
          }}
        />
      )}
      {!confirmed && !changing && inUse && (
        <FormAlert>
          <p>Este celular já está em uso em outro cadastro.</p>
        </FormAlert>
      )}
      {!confirmed && !changing && !inUse && (
        <>
          {alert && <FormAlert>{alert}</FormAlert>}
          <CodeForm
            text={text}
            action={action}
            codeRef={codeRef}
            codeError={deadCodeTexts[status.state] ?? (detail?.field === "code" ? detail.message : undefined)}
            onConfirmed={onConfirmed}
          />
        </>
      )}
      <div role="status" className="text-sm empty:sr-only">
        {confirmed ? (
          <p className="flex items-center gap-1.5">
            <CircleCheck className="size-5 text-success" aria-hidden />
            {text.confirmed}
          </p>
        ) : (
          !changing && notice()
        )}
      </div>
      {!confirmed && !changing && (
        <div className="flex flex-col gap-2 md:flex-row md:*:flex-1">
          {inUse ? (
            <Button asChild variant="outline" className="h-11">
              <Link href="/entrar">Entrar</Link>
            </Button>
          ) : (
            !blockTexts[block] && (
              <ResendButton
                availableAt={status.resend_available_at ? Date.parse(status.resend_available_at) : 0}
                onResend={() => {
                  if (!action.isPending) action.mutate({ type: "resend" });
                }}
              />
            )
          )}
          {channel === "phone" && (
            <Button
              ref={changeRef}
              type="button"
              variant="outline"
              className="h-11"
              onClick={() => {
                if (action.isPending) return;
                action.reset();
                setChanging(true);
              }}
            >
              Usar outro número
            </Button>
          )}
        </div>
      )}
    </section>
  );
}

function CodeForm({
  text,
  action,
  codeRef,
  codeError,
  onConfirmed,
}: {
  text: (typeof copy)[Channel];
  action: Action;
  codeRef: React.RefObject<HTMLInputElement | null>;
  codeError: string | undefined;
  onConfirmed: () => void;
}) {
  const { formState, handleSubmit, register, reset, setFocus } = useForm({
    resolver: zodResolver(codeSchema),
    defaultValues: { code: "" },
  });
  const { ref, ...code } = register("code");
  const resent = action.isSuccess && action.variables.type === "resend";

  useEffect(() => {
    if (resent) reset();
  }, [resent, reset]);

  const submit = handleSubmit(({ code }) => {
    if (action.isPending) return;
    action.mutate(
      { type: "confirm", code },
      {
        onSuccess: onConfirmed,
        onError: (failure) => {
          if (failure instanceof ApiError && failure.detail?.field === "code") {
            setFocus("code", { shouldSelect: true });
          }
        },
      },
    );
  });

  return (
    <form noValidate method="post" onSubmit={submit} className="space-y-4">
      <FormField label={text.label} error={formState.errors.code?.message ?? codeError}>
        {(props) => (
          <CodeField
            {...props}
            {...code}
            ref={(node) => {
              ref(node);
              codeRef.current = node;
            }}
            autoComplete={text.autoComplete}
          />
        )}
      </FormField>
      <SubmitButton pending={isRunning(action, "confirm")} pendingLabel="Confirmando…">
        {text.confirm}
      </SubmitButton>
    </form>
  );
}

function ChangePhoneForm({
  action,
  alert,
  onCancel,
  onSent,
  onReplacedWithoutCode,
}: {
  action: Action;
  alert: string | undefined;
  onCancel: () => void;
  onSent: () => void;
  onReplacedWithoutCode: () => void;
}) {
  const { formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(changeSchema),
    defaultValues: { phone: "" },
  });
  const sending = isRunning(action, "change");

  const submit = handleSubmit(({ phone }) => {
    action.mutate(
      { type: "change", phone },
      {
        onSuccess: onSent,
        onError: (failure) => {
          if (!(failure instanceof ApiError)) return;
          const { status, detail } = failure;
          if (status === 422) setError("phone", { message: detail?.message }, { shouldFocus: true });
          if (status === 502 || detail?.code === "sending_unavailable") onReplacedWithoutCode();
        },
      },
    );
  });

  return (
    <form ref={focusFirstInput} noValidate method="post" onSubmit={submit} className="space-y-4">
      {alert && <FormAlert>{alert}</FormAlert>}
      <FormField label="Novo celular com DDD" error={formState.errors.phone?.message}>
        {(props) => <PhoneField {...props} {...register("phone")} className="md:h-11" />}
      </FormField>
      <SubmitButton pending={sending} pendingLabel="Enviando…">
        Enviar código
      </SubmitButton>
      <Button
        type="button"
        variant="outline"
        className="h-11 w-full"
        aria-disabled={sending}
        onClick={sending ? undefined : onCancel}
      >
        Cancelar
      </Button>
    </form>
  );
}

function isRunning(action: Action, type: ChannelAction["type"]) {
  return action.isPending && action.variables.type === type;
}
