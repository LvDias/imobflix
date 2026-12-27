"use client";

import { useEffect, useRef, useState } from "react";
import { useRouter } from "next/navigation";
import { TermsChanged } from "@/components/shared/terms-watch";
import { LeaveDialog, useLeaveGuard } from "@/components/shared/leave-dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { ColumnsStep } from "./columns-step";
import { ConfirmedImports } from "./confirmed-imports";
import { FileStep } from "./file-step";
import { PreviewStep } from "./preview-step";
import { ResultStep } from "./result-step";
import { useImportFlow } from "./use-import-flow";

export function ImportPage() {
  const [started, setStarted] = useState(false);
  return (
    <FinancePage
      title="Importar extrato"
      description="Nada entra no livro até você confirmar no último botão."
      bookFixed={started}
      skeleton={<StepSkeleton />}
    >
      {({ book }) => <Import key={book.id} book={book} onStarted={setStarted} />}
    </FinancePage>
  );
}

function Import({ book, onStarted }: { book: Book; onStarted: (started: boolean) => void }) {
  const router = useRouter();
  const flow = useImportFlow(book);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const shown = useRef(flow.step);
  const [exit, setExit] = useState<string>();
  const { step } = flow;
  const { data: user } = useCurrentUser();

  useLeaveGuard(flow.dirty, setExit);
  useEffect(() => {
    onStarted(step !== "file");
    if (shown.current === step) return;
    shown.current = step;
    headingRef.current?.focus();
  }, [step, onStarted]);

  return (
    <>
      <TermsChanged dirty={flow.dirty} />
      <FinanceBlock query={flow.catalog} errorText="Não foi possível carregar a importação." skeleton={<StepSkeleton />}>
        {(catalog) => (
          <>
            {step === "file" && <FileStep book={book} accounts={catalog.accounts} flow={flow} headingRef={headingRef} />}
            {step === "file" && user?.undo_import_enabled && <ConfirmedImports bookId={book.id} />}
            {step === "columns" && <ColumnsStep book={book} flow={flow} headingRef={headingRef} />}
            {step === "preview" && flow.id && (
              <PreviewStep
                key={flow.id}
                book={book}
                id={flow.id}
                categories={catalog.categories}
                flow={flow}
                headingRef={headingRef}
              />
            )}
            {step === "result" && flow.result && (
              <ResultStep result={flow.result} onRestart={flow.restart} headingRef={headingRef} />
            )}
          </>
        )}
      </FinanceBlock>
      <LeaveDialog
        open={exit !== undefined}
        onStay={() => setExit(undefined)}
        onLeave={() => {
          setExit(undefined);
          if (exit) router.push(exit);
        }}
        fallbackFocus={headingRef}
        title="Sair sem importar?"
        description="O arquivo fica disponível por 24 horas, mas as linhas e categorias escolhidas se perdem."
        stayLabel="Continuar aqui"
        leaveLabel="Sair"
      />
    </>
  );
}

export function StepSkeleton() {
  return (
    <div className="space-y-4">
      <Skeleton className="h-6 w-48" />
      <Skeleton className="h-16 w-full max-w-xl" />
      <Skeleton className="h-16 w-full max-w-xl" />
    </div>
  );
}
