import { useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { LoadFailure } from "@/components/shared/load-failure";
import { useLateFile } from "@/components/shared/use-late-file";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import { Amount } from "./amount";
import type { MonthProps } from "./month-drawing";

const loadDrawing = () => import("./month-drawing").then(({ MonthDrawing }) => MonthDrawing);

export function MonthChart({ title, ...props }: MonthProps & { title: string }) {
  const [asTable, setAsTable] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const { loaded: Drawing, failed, retrying, retry } = useLateFile(loadDrawing);
  const wide = useMediaQuery("(min-width: 768px)");
  return (
    <div className="space-y-3">
      {asTable ? (
        <MonthTable title={title} {...props} />
      ) : (
        <div className={props.tall ? "min-h-[360px]" : "min-h-[220px]"}>
          {Drawing ? (
            <Drawing {...props} wide={wide} />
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
              <Skeleton className="h-[220px] w-full" />
            </Delayed>
          )}
        </div>
      )}
      <Button ref={buttonRef} variant="outline" className="h-11 md:h-9" onClick={() => setAsTable(!asTable)}>
        {asTable ? "Ver em gráfico" : "Ver em tabela"}
        <span className="sr-only">: {title}</span>
      </Button>
    </div>
  );
}

function MonthTable({ title, rows, columns, unit }: MonthProps & { title: string }) {
  return (
    <Table>
      <caption className="sr-only">{title}</caption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">Mês</TableHead>
          {columns.map(({ label }) => (
            <TableHead key={label} scope="col" className="text-right">
              {label}
            </TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map(({ key, label, values }) => (
          <TableRow key={key}>
            <TableHead scope="row" className="font-normal">
              {label}
            </TableHead>
            {columns.map((column, index) => (
              <TableCell key={column.label} className="text-right whitespace-normal">
                <Amount value={values[index]} unit={unit} />
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
