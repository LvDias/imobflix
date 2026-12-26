"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { QRCodeSVG } from "qrcode.react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { failureText } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { PasswordField } from "@/components/shared/password-field";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useStartTwoFactor, type TwoFactorSetup as Setup, type useConfirmTwoFactor } from "../api/use-two-factor";
import { CopyButton } from "@/components/shared/copy-button";
import { codeSchema, currentPasswordSchema, refusedField } from "./fields";
import { buttonClass, InlineForm } from "./inline-form";
import type { Forms } from "./security-page";
import { CheckAgain } from "./check-again";
import { stillText, unsureText, type IsOnNow } from "./two-factor-doubt";
import { focusOnPage, isUnderDialog, useWaitsFor } from "./use-form-focus";

export function TwoFactorSetup({
  forms,
  confirm,
  isOnNow,
  onAlreadyOn,
  onCodesMissed,
  onCancel,
}: {
  forms: Forms;
  confirm: ReturnType<typeof useConfirmTwoFactor>;
  isOnNow: IsOnNow;
  onAlreadyOn: () => void;
  onCodesMissed: () => void;
  onCancel: () => void;
}) {
  const [setup, setSetup] = useState<Setup | null>(null);
  const [added, setAdded] = useState(false);
  const [expired, setExpired] = useState(false);
  useWaitsFor(forms, setup !== null && "Antes, termine de ativar as duas etapas ou cancele.");

  if (!setup) {
    return (
      <PasswordStep
        expired={expired}
        isOnNow={isOnNow}
        onAlreadyOn={onAlreadyOn}
        onStarted={setSetup}
        onCancel={onCancel}
      />
    );
  }
  if (!added) return <KeyStep setup={setup} onContinue={() => setAdded(true)} onCancel={onCancel} />;
  return (
    <CodeStep
      confirm={confirm}
      isOnNow={isOnNow}
      onCodesMissed={onCodesMissed}
      onExpired={() => {
        setSetup(null);
        setAdded(false);
        setExpired(true);
      }}
      onCancel={onCancel}
    />
  );
}

function PasswordStep({
  expired,
  isOnNow,
  onAlreadyOn,
  onStarted,
  onCancel,
}: {
  expired: boolean;
  isOnNow: IsOnNow;
  onAlreadyOn: () => void;
  onStarted: (setup: Setup) => void;
  onCancel: () => void;
}) {
  const [sending, setSending] = useState(false);
  const [unsure, setUnsure] = useState(false);
  const { mutateAsync, error } = useStartTwoFactor();
  const { control, formState, handleSubmit, register, setError } = useForm({
    resolver: zodResolver(z.object({ current_password: currentPasswordSchema })),
    defaultValues: { current_password: "" },
  });
  const password = useWatch({ control, name: "current_password" });

  async function check() {
    const isOn = await isOnNow("on");
    if (isOn) onAlreadyOn();
    setUnsure(isOn === undefined);
  }

  const submit = handleSubmit(async ({ current_password }) => {
    setSending(true);
    setUnsure(false);
    try {
      onStarted(await mutateAsync(current_password));
    } catch (failure) {
      const refused = refusedField(failure);
      if (refused) setError("current_password", { message: refused.message }, { shouldFocus: !isUnderDialog() });
      if (failure instanceof ApiError && failure.status === 409) await check();
    } finally {
      setSending(false);
    }
  });

  const earlier = expired && !formState.isSubmitted && !error && "Esta ativação não vale mais. Comece de novo.";
  return (
    <InlineForm
      alert={unsure ? unsureText.on : earlier || (error && !refusedField(error) && failureText(error))}
      pending={sending}
      submitLabel="Continuar"
      pendingLabel="Conferindo…"
      secondary={unsure && <CheckAgain pending={sending} onPending={setSending} check={check} />}
      onSubmit={submit}
      onCancel={onCancel}
    >
      <h3 className="font-semibold">Etapa 1 de 4: confirme sua senha</h3>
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

function KeyStep({ setup, onContinue, onCancel }: { setup: Setup; onContinue: () => void; onCancel: () => void }) {
  const [showQr, setShowQr] = useState(false);
  return (
    <div className="space-y-4">
      <h3 ref={focusOnPage} tabIndex={-1} className="font-semibold">
        Etapa 2 de 4: adicione ao aplicativo
      </h3>
      <p className="text-sm">Use um aplicativo autenticador, como o Google Authenticator.</p>
      <div className="flex flex-col gap-4 md:flex-row md:items-start">
        <Button asChild className="h-11 md:hidden">
          <a href={setup.otpauth_uri}>Abrir no aplicativo</a>
        </Button>
        <div className="space-y-2 md:order-last">
          <p className="text-sm">Ou copie a chave</p>
          <p className="font-mono wrap-anywhere">{setup.secret.match(/.{1,4}/g)?.join(" ")}</p>
          <CopyButton text={setup.secret}>Copiar chave</CopyButton>
        </div>
        <Button
          type="button"
          variant="outline"
          className="h-11 md:hidden"
          aria-expanded={showQr}
          onClick={() => setShowQr(!showQr)}
        >
          {showQr ? "Ocultar QR code" : "Mostrar QR code"}
        </Button>
        <QRCodeSVG
          value={setup.otpauth_uri}
          size={200}
          marginSize={4}
          aria-label="QR code para o aplicativo autenticador"
          className={showQr ? "shrink-0 self-center rounded-md md:self-start" : "hidden shrink-0 rounded-md md:block"}
        />
      </div>
      <div className="flex flex-col gap-2 md:flex-row">
        <Button type="button" className={buttonClass} onClick={onContinue}>
          Continuar
        </Button>
        <Button type="button" variant="outline" className={buttonClass} onClick={onCancel}>
          Cancelar
        </Button>
      </div>
    </div>
  );
}

function CodeStep({
  confirm,
  isOnNow,
  onCodesMissed,
  onExpired,
  onCancel,
}: {
  confirm: ReturnType<typeof useConfirmTwoFactor>;
  isOnNow: IsOnNow;
  onCodesMissed: () => void;
  onExpired: () => void;
  onCancel: () => void;
}) {
  const [alert, setAlert] = useState<string>();
  const [sending, setSending] = useState(false);
  const { formState, handleSubmit, register, setError, setFocus } = useForm({
    resolver: zodResolver(z.object({ code: codeSchema })),
    defaultValues: { code: "" },
  });

  // `ifOff`: what to do when it was read now, and is off.
  async function check(ifOff = () => setAlert(stillText.on)) {
    const isOn = await isOnNow("on");
    if (isOn) onCodesMissed();
    else if (isOn === undefined) setAlert(unsureText.on);
    else ifOff();
  }

  const submit = handleSubmit(async ({ code }) => {
    setAlert(undefined);
    setSending(true);
    try {
      await confirm.mutateAsync(code);
    } catch (failure) {
      if (!(failure instanceof Error)) return;
      if (refusedField(failure)) {
        setError("code", { message: "Código incorreto. Confira também se o horário do celular está certo." });
        if (!isUnderDialog()) setFocus("code", { shouldSelect: true });
        return;
      }
      if (isUnconfirmed(failure)) await check();
      else if (failure instanceof ApiError && failure.status === 409) await check(onExpired);
      else setAlert(failureText(failure));
    } finally {
      setSending(false);
    }
  });

  return (
    <InlineForm
      alert={alert}
      secondary={alert === unsureText.on && <CheckAgain pending={sending} onPending={setSending} check={() => check()} />}
      pending={sending}
      submitLabel="Ativar verificação"
      pendingLabel={alert === unsureText.on ? "Conferindo…" : "Ativando…"}
      focusOnOpen={false}
      onSubmit={submit}
      onCancel={onCancel}
    >
      <h3 ref={focusOnPage} tabIndex={-1} className="font-semibold">
        Etapa 3 de 4: confirme o código
      </h3>
      <FormField label="Código do aplicativo" error={formState.errors.code?.message}>
        {(field) => <CodeField {...field} {...register("code")} autoComplete="off" />}
      </FormField>
    </InlineForm>
  );
}
