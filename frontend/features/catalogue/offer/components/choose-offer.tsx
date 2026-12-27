"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { holdWords, type DeskRow } from "@/components/shared/listing-copy/holds";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { SearchField } from "@/components/shared/search-field";
import { Button } from "@/components/ui/button";
import { useDesk } from "../api/use-offers";
import { OfferSummary } from "./offer-summary";
import { action } from "./take-out";

// Nothing is saved here: the property goes to the catalogue at the end of its sheet.
export function ChooseOffer({ onChosen }: { onChosen: (id: string) => void }) {
  const [search, setSearch] = useState("");
  const [onlyReady, setOnlyReady] = useState(true);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useDesk({ is_offered: false, only_ready: onlyReady, search: search || undefined });
  return (
    <>
      <SearchField label="Buscar pelo título ou código" search={search} onSearch={setSearch} ref={searchRef} />
      <CheckboxRow
        label="Só os que podem ir ao catálogo"
        checked={onlyReady}
        onCheckedChange={(checked) => setOnlyReady(checked === true)}
      />
      <RecordBlock query={query} headingRef={searchRef} what="os seus imóveis">
        {({ pages }) => {
          const rows = pages.flatMap(({ data }) => data);
          if (rows.length === 0) {
            return (
              <p className="text-sm text-muted-foreground">
                {search
                  ? "Nenhum imóvel com esta busca."
                  : onlyReady
                    ? "Nenhum outro imóvel pode ir ao catálogo agora. Desmarque a opção acima para ver o que falta em cada um."
                    : "Todos os seus imóveis à venda já estão no catálogo."}
              </p>
            );
          }
          return (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((row) => (
                  <li key={row.property_id} tabIndex={-1} className="py-3 text-sm">
                    <Choice row={row} onChosen={onChosen} />
                  </li>
                ))}
              </ul>
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            </>
          );
        }}
      </RecordBlock>
    </>
  );
}

function Choice({ row, onChosen }: { row: DeskRow; onChosen: (id: string) => void }) {
  const { code, holds, property_id: id } = row;
  // These two are what the sheet asks.
  const blocks = holds.filter((hold) => hold !== "not_checked" && hold !== "partners_not_confirmed").map((hold) => holdWords[hold]);
  return (
    <OfferSummary row={row}>
      {blocks.map(({ reason, way }) => (
        <div key={reason} className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <p className="text-muted-foreground">Não pode ir: {reason}.</p>
          {typeof way === "object" && (
            <Button asChild variant="outline" className={action}>
              <Link href={`/imoveis/${id}${way.hash}`}>
                {way.label}{" "}
                <span className="sr-only">de {code}</span>
              </Link>
            </Button>
          )}
        </div>
      ))}
      {blocks.length === 0 && (
        <Button type="button" variant="outline" className={action} onClick={() => onChosen(id)}>
          Escolher{" "}
          <span className="sr-only">{code}</span>
        </Button>
      )}
    </OfferSummary>
  );
}
