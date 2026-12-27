"use client";

import { useEffect, useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Download } from "lucide-react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { csvName, downloadCsv } from "@/lib/formula/csv";
import { downloadLimit, readAllEntries, type EntryQuery } from "../api/entries";
import { entriesFile } from "../entries-file";

const tooMany = `São mais de ${downloadLimit.toLocaleString("pt-BR")} lançamentos, o limite da planilha. Escolha um mês ou use um filtro.`;
const changed = "Os lançamentos mudaram enquanto a planilha era preparada. Baixe de novo.";

/** Give it a `key` with the filter: another filter gives up what was being read. */
export function DownloadEntries({ bookId, query, title, notes }: { bookId: string; query: EntryQuery; title: string; notes: string[] }) {
  const client = useQueryClient();
  const running = useRef<AbortController>(undefined);
  const { mutateAsync, isPending } = useMutation({
    mutationFn: (signal: AbortSignal) => readAllEntries(bookId, query, signal),
  });

  useEffect(
    () => () => {
      running.current?.abort();
      running.current = undefined;
    },
    [],
  );

  async function download() {
    if (running.current) return;
    const attempt = new AbortController();
    running.current = attempt;
    try {
      const entries = await mutateAsync(attempt.signal);
      if (attempt.signal.aborted) return;
      if (entries === "too-many") toast.error(tooMany);
      else if (entries === "changed") {
        toast.error(changed);
        void client.invalidateQueries({ queryKey: ["finance"] });
      } else {
        downloadCsv(csvName(title), entriesFile(entries, notes));
        toast.success("Arquivo baixado.");
      }
    } catch (error) {
      if (attempt.signal.aborted || !(error instanceof Error)) return;
      // The book is gone, and the page says it once its list is read again.
      if (error instanceof ApiError && error.status === 404) void client.invalidateQueries({ queryKey: ["finance"] });
      else toast.error(failureText(error));
    }
    running.current = undefined;
  }

  return (
    <div>
      <Button
        variant="outline"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-disabled={isPending}
        onClick={() => void download()}
      >
        <Download aria-hidden />
        {isPending ? "Preparando…" : "Baixar em planilha"}
      </Button>
      <p role="status" className="sr-only">
        {isPending && "Preparando…"}
      </p>
    </div>
  );
}
