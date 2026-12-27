"use client";

import { useRef, useState } from "react";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { SearchField } from "@/components/shared/search-field";
import { useListings, type Listing } from "../api/use-my-site";
import { Cover, Prices } from "./listing-row";
import { reasonsOf } from "./words";

// Nothing is saved here: each one goes to the site when its texts are checked.
export function ChooseForm({ room, onChosen }: { room: number; onChosen: (ids: string[]) => void }) {
  const [search, setSearch] = useState("");
  const [onlyReady, setOnlyReady] = useState(true);
  const [chosen, setChosen] = useState<string[]>([]);
  const [problem, setProblem] = useState<string>();
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useListings({ is_chosen: false, only_ready: onlyReady, search: search || undefined });

  function toggle(id: string, isChosen: boolean) {
    setProblem(undefined);
    setChosen((before) => (isChosen ? [...before, id] : before.filter((other) => other !== id)));
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (chosen.length === 0) return setProblem("Marque pelo menos um imóvel.");
        if (chosen.length > room) return setProblem("O site aceita até 200 imóveis.");
        onChosen(chosen);
      }}
    >
      <SearchField label="Buscar pelo título ou código" search={search} onSearch={setSearch} ref={searchRef} />
      <CheckboxRow label="Só os que podem ir ao site" checked={onlyReady} onCheckedChange={(checked) => setOnlyReady(checked === true)} />
      <RecordBlock query={query} headingRef={searchRef} what="os seus imóveis">
        {({ pages }) => {
          const rows = pages.flatMap(({ data }) => data);
          if (rows.length === 0) {
            return (
              <p className="text-sm text-muted-foreground">
                {search
                  ? "Nenhum imóvel com esta busca."
                  : onlyReady
                    ? "Nenhum outro imóvel pode ir ao site agora. Desmarque a opção acima para ver o que falta em cada um."
                    : "Todos os seus imóveis já foram escolhidos."}
              </p>
            );
          }
          return (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((listing) => (
                  <li key={listing.property_id} tabIndex={-1} className="flex items-start gap-3 py-3 text-sm">
                    <Cover listing={listing} />
                    <Choice
                      listing={listing}
                      isChosen={chosen.includes(listing.property_id)}
                      onChange={(isChosen) => toggle(listing.property_id, isChosen)}
                    />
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
      <p role="alert" className="text-sm text-destructive empty:sr-only">
        {problem}
      </p>
      <FormSheetFooter dirty={chosen.length > 0} pending={false}>
        {chosen.length > 0 ? `Conferir ${chosen.length}` : "Conferir"}
      </FormSheetFooter>
    </form>
  );
}

function Choice({ listing, isChosen, onChange }: { listing: Listing; isChosen: boolean; onChange: (isChosen: boolean) => void }) {
  const { code, holds, purposes, title } = listing;
  // One open purpose is enough, and what was never checked is what comes next.
  const isReady = holds.every((hold) => hold === "not_checked") && purposes.some((purpose) => purpose.holds.length === 0);
  const reasons = reasonsOf(listing).filter(({ way }) => way);
  return (
    <div className="min-w-0 flex-1 space-y-1">
      {isReady ? (
        <CheckboxRow label={`${title}, ${code}`} checked={isChosen} onCheckedChange={(checked) => onChange(checked === true)} />
      ) : (
        <p className="wrap-anywhere">
          {title}, {code}
        </p>
      )}
      <Prices listing={listing} />
      {reasons.map(({ text }) => (
        <p key={text} className="text-muted-foreground">
          {text}
        </p>
      ))}
    </div>
  );
}
