"use client";

import { useRef } from "react";
import { Button } from "@/components/ui/button";
import { useErasures } from "@/features/customers/shared/api/use-erasures";
import { useBroughtBySomeoneElse } from "@/features/customers/shared/api/use-ownership";
import { AskErasureSheet } from "@/features/customers/shared/components/ask-erasure-sheet";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import type { PrivacyActionsType } from "@/features/customers/shared/components/privacy-slots";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { AnonymizeSheet } from "./anonymize-sheet";
import { ExportSheet } from "./export-sheet";
import { MergeSheet } from "./merge-sheet";
import { WhatIsErased } from "./what-is-erased";

const buttonClass = "h-11 md:h-9";

export const PrivacyActions: PrivacyActionsType = ({ contact, mergeWith, onMergeClosed }) => {
  const mergeRef = useRef<HTMLButtonElement>(null);
  const exportRef = useRef<HTMLButtonElement>(null);
  const merging = useSheet(mergeRef);
  const exporting = useSheet(exportRef);
  const anonymizing = useSheet(exportRef);
  const asking = useSheet(exportRef);
  const canManage = useCanManagePrivacy();
  const canExport = useCanSeeDocuments() && canManage;
  const brokerId = contact.origin?.owner_id;
  // If the members fail, Anonimizar stays: the API refuses it for the customer of someone else, and the sheet then offers the request.
  const { ofSomeoneElse, isPending } = useBroughtBySomeoneElse(brokerId, canManage);
  const { data: openRequests } = useErasures({ contact_id: contact.id, status: "open" });
  const isAsked = openRequests?.data.some(({ block, document_id }) => !block && !document_id);

  function exportInstead() {
    anonymizing.landOn(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
    anonymizing.sheet.onOpenChange(false);
    if (exportRef.current) exporting.show(exportRef.current);
  }

  function askInstead() {
    anonymizing.landOn(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
    anonymizing.sheet.onOpenChange(false);
    if (exportRef.current) asking.show(exportRef.current);
  }

  return (
    <div className="flex flex-wrap gap-2">
      <Button
        ref={mergeRef}
        variant="outline"
        className={buttonClass}
        onClick={(event) => merging.show(event.currentTarget)}
      >
        Unir com outro cadastro
      </Button>
      {canExport && (
        <Button
          ref={exportRef}
          variant="outline"
          className={buttonClass}
          onClick={(event) => exporting.show(event.currentTarget)}
        >
          Exportar dados
        </Button>
      )}
      {canManage && ofSomeoneElse && !isAsked && (
        <Button
          variant="outline"
          className={`${buttonClass} text-destructive`}
          onClick={(event) => asking.show(event.currentTarget)}
        >
          Pedir para apagar
        </Button>
      )}
      {canManage && !ofSomeoneElse && !isPending && (
        <Button
          variant="outline"
          className={`${buttonClass} text-destructive`}
          onClick={(event) => anonymizing.show(event.currentTarget)}
        >
          Anonimizar
        </Button>
      )}
      <MergeSheet
        contact={contact}
        other={mergeWith}
        sheet={{
          ...merging.sheet,
          open: merging.sheet.open || Boolean(mergeWith),
          onOpenChange(open) {
            const opener = mergeWith?.opener;
            if (opener) merging.landOn(() => (opener.isConnected ? opener : null));
            merging.sheet.onOpenChange(open);
            if (!open) onMergeClosed();
          },
        }}
      />
      {canExport && <ExportSheet contact={contact} sheet={exporting.sheet} />}
      {canManage && (
        <AnonymizeSheet contact={contact} sheet={anonymizing.sheet} onExport={canExport ? exportInstead : undefined} onAsk={contact.origin ? askInstead : undefined} />
      )}
      {canManage && contact.origin && (
        <AskErasureSheet contact={contact} brokerId={brokerId ?? undefined} control={asking}>
          {(id, preview) => (
            <>
              <WhatIsErased id={id} deals={preview.deals_with_other_people} />
              <WhatHappensToProperties id={`${id}-properties`} preview={preview} />
            </>
          )}
        </AskErasureSheet>
      )}
    </div>
  );
};
