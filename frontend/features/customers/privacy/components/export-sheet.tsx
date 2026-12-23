"use client";

import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { useFiles } from "@/features/customers/shared/api/use-files";
import { FileList } from "@/features/customers/shared/components/file-list";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { exportContact } from "../api/use-privacy";

const revokeAfterMs = 40_000;

function download(content: unknown) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(content, null, 2)], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "dados-do-cliente.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), revokeAfterMs);
}

function exportFailure(error: Error) {
  if (!(error instanceof ApiError)) return "Não foi possível preparar o arquivo. Tente de novo.";
  if (error.status === 429) {
    const minutes = Math.ceil((error.retryAfter ?? 0) / 60);
    const wait = minutes > 0 ? `Tente de novo em ${minutes} ${minutes === 1 ? "minuto" : "minutos"}.` : "Tente de novo mais tarde.";
    return `Você chegou ao limite de 10 exportações por hora. ${wait}`;
  }
  if (error.status === 404) return "Não encontramos este cliente. Ele pode ter sido removido ou unido a outro cadastro.";
  if (error.status === 403) return failureText(error);
  return "Não foi possível preparar o arquivo. Tente de novo.";
}

export function ExportSheet({ contact, sheet }: { contact: Person; sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title={`Exportar dados de ${contact.name}`} startsAtTitle {...sheet}>
      <ExportForm contactId={contact.id} />
    </FormSheet>
  );
}

function ExportForm({ contactId }: { contactId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, reload } = useFiles({ contact_id: contactId });
  const running = useRef<AbortController>(undefined);
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<string>();

  useEffect(
    () => () => {
      running.current?.abort();
      running.current = undefined;
      setPending(false);
    },
    [],
  );

  async function prepare() {
    if (running.current) return;
    const attempt = new AbortController();
    running.current = attempt;
    setPending(true);
    setFailure(undefined);
    try {
      const content = await exportContact(contactId, attempt.signal);
      if (attempt.signal.aborted) return;
      download(content);
      toast.success("Arquivo baixado.");
    } catch (error) {
      if (attempt.signal.aborted) return;
      if (error instanceof Error) setFailure(exportFailure(error));
    }
    running.current = undefined;
    setPending(false);
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        void prepare();
      }}
    >
      {failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure}</FormAlert>
        </div>
      )}
      <div className="space-y-2 text-sm">
        <p>
          O arquivo reúne tudo o que está guardado sobre esta pessoa, inclusive documentos sem máscara. Entregue só a ela.
        </p>
        <p>A exportação fica registrada na auditoria.</p>
      </div>
      <section aria-labelledby="arquivos-da-pessoa" className="space-y-3">
        <h3 id="arquivos-da-pessoa" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          Arquivos desta pessoa
        </h3>
        <p className="text-sm">O arquivo baixado lista estes arquivos, mas não os contém. Abra cada um para entregar.</p>
        <RecordBlock query={query} headingRef={headingRef}>
          {(files) => <FileList files={files} headingRef={headingRef} onGone={reload} />}
        </RecordBlock>
      </section>
      <FormSheetFooter dirty={false} pending={pending} pendingLabel="Preparando…">
        Baixar arquivo
      </FormSheetFooter>
    </form>
  );
}
