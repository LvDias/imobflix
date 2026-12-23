"use client";

import { CopyButton } from "@/components/shared/copy-button";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { Textarea } from "@/components/ui/textarea";
import type { LeadForm } from "../api/use-lead-forms";
import { leadFormHtml } from "./lead-form-html";

export function LeadFormCode({ form, notice }: { form: LeadForm; notice?: string }) {
  const code = leadFormHtml(form, window.location.origin);
  return (
    <>
      {notice && (
        <p ref={focusOnMount} tabIndex={-1} className="rounded-md border p-3 text-sm">
          {notice}
        </p>
      )}
      <div className="space-y-2">
        <CopyButton text={code}>Copiar código</CopyButton>
      </div>
      <FormField label="Código do formulário">
        {(control) => (
          <Textarea
            {...control}
            readOnly
            spellCheck={false}
            value={code}
            className="h-64 resize-none font-mono text-xs field-sizing-fixed md:text-xs"
            onFocus={(event) => event.currentTarget.select()}
          />
        )}
      </FormField>
      <ol className="list-decimal space-y-2 pl-5 text-sm">
        <li>Copie o código.</li>
        <li>No WordPress, edite a página e adicione o bloco HTML personalizado.</li>
        <li>Cole, publique e envie um teste.</li>
      </ol>
      <p className="text-sm text-muted-foreground">
        Se o formulário não enviar, o seu WordPress pode estar removendo scripts. Cole o código com um usuário
        administrador ou fale com quem cuida do site.
      </p>
    </>
  );
}
