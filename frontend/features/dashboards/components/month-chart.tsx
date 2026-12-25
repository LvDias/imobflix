import { useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { LoadFailure } from "@/components/shared/load-failure";
import { useLateFile } from "@/components/shared/use-late-file";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useMediaQuery } from "@/lib/use-media-query";
import type { MonthProps } from "./month-drawing";
import { NumbersTable } from "./numbers-table";

const loadDrawing = () => import("./month-drawing").then(({ MonthDrawing }) => MonthDrawing);

export function MonthChart({ title, ...props }: MonthProps & { title: string }) {
  const [asTable, setAsTable] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { loaded: Drawing, failed, retrying, retry } = useLateFile(loadDrawing);
  const wide = useMediaQuery("(min-width: 768px)");
  // The same as the variant `large-text` of globals.css.
  const isLargeText = useMediaQuery("(width < 20rem)");
  return (
    <div className="flex flex-1 flex-col gap-3">
      {asTable ? (
        <NumbersTable title={title} head="Mês" {...props} />
      ) : (
        <div className="relative flex min-h-28 flex-1 flex-col">
          {Drawing ? (
            <Drawing {...props} wide={wide} isLargeText={isLargeText} />
          ) : failed ? (
            <LoadFailure
              retrying={retrying}
              onRetry={() => {
                buttonRef.current?.focus();
                retry();
              }}
            >
              Não foi possível abrir o gráfico. Os números estão em “Ver em tabela”.
            </LoadFailure>
          ) : (
            <Delayed>
              <span className="sr-only">Carregando o gráfico…</span>
              <Skeleton className="w-full flex-1" />
            </Delayed>
          )}
        </div>
      )}
      <Button ref={buttonRef} variant="outline" className="h-11 self-start md:h-9" onClick={() => setAsTable(!asTable)}>
        {asTable ? "Ver em gráfico" : "Ver em tabela"}
        <span className="sr-only">: {title}</span>
      </Button>
    </div>
  );
}
