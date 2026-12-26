"use client";

import { useRef } from "react";
import { useRowNote } from "@/components/shared/record-rows";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { useContactConsents } from "../api/use-record";

// Whoever never came from the site sees nothing here, but a failure always says so.
export function SiteConsents({
  contactId,
  headingRef,
}: {
  contactId: string;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  const query = useContactConsents(contactId);
  const isUnproven = query.data?.rows.some(({ consent_version }) => typeof consent_version !== "number");
  useRowNote(isUnproven && "Autorização sem comprovante", true);
  return (
    <div className="mt-2 space-y-3 empty:hidden">
      <RecordBlock query={query} headingRef={headingRef} what="os envios do site">
        {({ rows }) =>
          rows.length > 0 && (
            <>
              <ul ref={listRef} className="space-y-3">
                {rows.map(({ id, accepted_at, consent_version, page_url }) => {
                  const day = formatDay(localDateTime(accepted_at).date);
                  return (
                    <li key={id} tabIndex={-1}>
                      {typeof consent_version === "number" ? (
                        `Autorização pelo site em ${day}${page_url ? `, na página ${page_url}` : ""}.`
                      ) : (
                        <>
                          <p>
                            <span className="font-semibold">Autorização sem comprovante</span> · envio do site em {day}
                          </p>
                          <p className="text-muted-foreground">
                            Não conseguimos comprovar qual texto esta pessoa viu. Use os dados desse envio só para
                            responder ao que ela pediu.
                          </p>
                        </>
                      )}
                    </li>
                  );
                })}
              </ul>
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            </>
          )
        }
      </RecordBlock>
    </div>
  );
}
