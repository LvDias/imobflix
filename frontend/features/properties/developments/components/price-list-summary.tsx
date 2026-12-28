"use client";

import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";
import { formatDay } from "@/components/shared/dates";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import type { Development } from "../api/use-developments";
import { daysText, expiredText } from "../format";
import { AllPriceLists } from "./all-price-lists";
import { correctButtonId, nextListButtonId, PriceListSheet, type PriceListEditor } from "./price-list-form";

export function PriceListSummary({
  development,
  editor,
  sectionRef,
}: {
  development: Development;
  editor: PriceListEditor;
  sectionRef: React.RefObject<HTMLElement | null>;
}) {
  const [showsAll, setShowsAll] = useState(false);
  const opener = useRef<HTMLElement>(null);
  const { canWrite } = usePropertyPermissions();
  const { floor_plans, next_price_list: next, price_list: list, price_lists_count: count } = development;
  const expiredOn = list?.state === "expired" && list.ends_on;
  const canPrice = canWrite && floor_plans.length > 0;
  function showAll(event: React.MouseEvent<HTMLElement>) {
    opener.current = event.currentTarget;
    setShowsAll(true);
  }

  return (
    <div className="space-y-3 rounded-lg border p-4 text-sm">
      {list && expiredOn && (
        <Alert role="note">
          <TriangleAlert aria-hidden />
          <AlertDescription className="text-foreground tabular-nums">{expiredText(expiredOn)}</AlertDescription>
        </Alert>
      )}
      {list && !expiredOn && <p className="tabular-nums">Tabela de {daysText(list)}</p>}
      {next && (
        <div className="flex flex-wrap items-center gap-x-3">
          <p className="tabular-nums">
            {list ? "Nova tabela a partir de" : "A primeira tabela vale a partir de"} {formatDay(next.starts_on)}.
          </p>
          <Button id={nextListButtonId} variant="outline" className="h-11 md:h-9" onClick={showAll}>
            Ver <span className="sr-only">a tabela de {formatDay(next.starts_on)}</span>
          </Button>
        </div>
      )}
      {!list && !next && (
        <p>{floor_plans.length > 0 ? "Nenhuma tabela de preços." : "Cadastre uma planta para informar os preços."}</p>
      )}
      {(canPrice || count > 0) && (
        <div className="flex flex-wrap gap-2">
          {canPrice && (
            <Button variant="outline" className="h-11 md:h-9" onClick={(event) => editor.show(event.currentTarget)}>
              Nova tabela
            </Button>
          )}
          {canPrice && (
            <Button variant="outline" className="h-11 md:h-9" onClick={(event) => editor.showImport(event.currentTarget)}>
              Importar planilha
            </Button>
          )}
          {canPrice && list && (
            <Button
              id={correctButtonId}
              variant="outline"
              className="h-11 md:h-9"
              onClick={(event) => editor.show(event.currentTarget, list.id)}
            >
              Corrigir tabela
            </Button>
          )}
          {count > 0 && (
            <Button variant="outline" className="h-11 md:h-9" onClick={showAll}>
              Todas as tabelas ({count})
            </Button>
          )}
        </div>
      )}
      {(list || next || count > 0) && (
        <p className="text-muted-foreground">
          Valores cadastrados nesta conta. Confirme com a construtora antes de oferecer. O saldo pode ser corrigido até a
          entrega.
        </p>
      )}
      {/* Outside of the conditions: a list or a floor plan that leaves must not take the open sheet away. */}
      <AllPriceLists
        development={development}
        open={showsAll}
        onOpenChange={setShowsAll}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          (opener.current?.isConnected ? opener.current : sectionRef.current)?.focus();
        }}
      />
      {canWrite && <PriceListSheet development={development} editor={editor} />}
    </div>
  );
}
