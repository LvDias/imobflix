"use client";

import { useRef, useState } from "react";
import { CodeField } from "@/components/shared/code-field";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { submitFailed } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { PasswordField } from "@/components/shared/password-field";
import { passwordError } from "@/components/shared/password-rules";
import { PhoneField } from "@/components/shared/phone-field";
import { ResendButton } from "@/components/shared/resend-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { VisibilityBadge } from "@/components/shared/visibility-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Textarea } from "@/components/ui/textarea";
import { SharedGallery } from "./shared-gallery";

export function ComponentGallery() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [password, setPassword] = useState("");
  const [submitted, setSubmitted] = useState(false);
  const [pending, setPending] = useState(false);
  const [availableAt, setAvailableAt] = useState(0);
  const [removed, setRemoved] = useState(false);

  return (
    <div className="space-y-6">
      <PageHeader title="Componentes" description="Só existe na compilação dos testes." />
      <form
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          setSubmitted(true);
        }}
      >
        {submitted && <FormAlert>{submitFailed}</FormAlert>}
        <FormField label="Celular com DDD" help="Use um número com WhatsApp.">
          {(control) => <PhoneField {...control} />}
        </FormField>
        <FormField label="Senha" error={submitted && passwordError(password)}>
          {(control) => (
            <PasswordField
              {...control}
              showRules
              autoComplete="new-password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          )}
        </FormField>
        <FormField label="Código do celular">
          {(control) => <CodeField {...control} autoComplete="one-time-code" />}
        </FormField>
        <FormField label="Estado (UF)">
          {(control) => (
            <NativeSelect {...control}>
              <NativeSelectOption value="SP">São Paulo</NativeSelectOption>
              <NativeSelectOption value="RJ">Rio de Janeiro</NativeSelectOption>
            </NativeSelect>
          )}
        </FormField>
        <FormField label="Apresentação (opcional)">{(control) => <Textarea {...control} />}</FormField>
        <RadioGroup defaultValue="cpf" aria-label="Titular da conta">
          <Label className="min-h-11">
            <RadioGroupItem value="cpf" />
            Pessoa física (CPF)
          </Label>
          <Label className="min-h-11">
            <RadioGroupItem value="cnpj" />
            Pessoa jurídica (CNPJ)
          </Label>
        </RadioGroup>
        <Label className="min-h-11">
          <Checkbox />
          Guardei os códigos em um lugar seguro.
        </Label>
        <SubmitButton pending={pending} pendingLabel="Enviando…">
          Continuar
        </SubmitButton>
      </form>
      <section className="space-y-4">
        <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          Ações
        </h2>
        <div className="flex gap-2">
          <VisibilityBadge visibility="public" />
          <VisibilityBadge visibility="private" />
        </div>
        <Button variant="outline" className="h-11" onClick={() => setPending(true)}>
          Simular envio
        </Button>
        <ResendButton availableAt={availableAt} onResend={() => setAvailableAt(Date.now() + 60_000)} />
        {!removed && (
          <ConfirmDialog
            trigger={
              <Button variant="destructive" className="h-11">
                Remover da conta
              </Button>
            }
            title="Remover Ana Exemplo?"
            description="A pessoa perde o acesso imediatamente. O que ela registrou continua na conta."
            confirmLabel="Remover membro"
            onConfirm={() => setRemoved(true)}
            headingRef={headingRef}
          />
        )}
      </section>
      <SharedGallery />
    </div>
  );
}
