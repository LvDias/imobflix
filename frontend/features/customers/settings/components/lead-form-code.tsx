"use client";

import { useRef } from "react";
import { CopyButton } from "@/components/shared/copy-button";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { Textarea } from "@/components/ui/textarea";
import type { LeadForm } from "../api/use-lead-forms";
import { AddNotice } from "./add-notice";
import { leadFormHtml } from "./lead-form-html";

export function LeadFormCode({
  form,
  notice,
  onNoticeAdded,
  onGone,
}: {
  form: LeadForm;
  notice?: string;
  onNoticeAdded: (saved: LeadForm) => void;
  onGone: () => Promise<void>;
}) {
  const copyRef = useRef<HTMLDivElement>(null);
  const code = leadFormHtml(form, window.location.origin);
  return (
    <>
      {notice && (
        // Another version is another code: the sentence takes the focus again, even when it is the same.
        <p key={form.version} ref={focusOnMount} tabIndex={-1} className="rounded-md border p-3 text-sm">
          {notice}
        </p>
      )}
      {!form.is_notice_current && <AddNotice form={form} headingRef={copyRef} onAdded={onNoticeAdded} onGone={onGone} />}
      <div ref={copyRef} tabIndex={-1} className="space-y-2">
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
