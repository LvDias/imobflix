"use client";

import { useRef } from "react";
import { Button } from "@/components/ui/button";
import { useCanManagePrivacy, useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import type { PrivacyActionsType } from "@/features/customers/shared/components/privacy-slots";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { AnonymizeSheet } from "./anonymize-sheet";
import { ExportSheet } from "./export-sheet";
import { MergeSheet } from "./merge-sheet";

const buttonClass = "h-11 md:h-9";

export const PrivacyActions: PrivacyActionsType = ({ contact, mergeWith, onMergeClosed }) => {
  const mergeRef = useRef<HTMLButtonElement>(null);
  const exportRef = useRef<HTMLButtonElement>(null);
  const merging = useSheet(mergeRef);
  const exporting = useSheet(exportRef);
  const anonymizing = useSheet(exportRef);
  const canManage = useCanManagePrivacy();
  const canExport = useCanSeeDocuments() && canManage;

  function exportInstead() {
    anonymizing.landOn(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
    anonymizing.sheet.onOpenChange(false);
    if (exportRef.current) exporting.show(exportRef.current);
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
      {canManage && (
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
        <AnonymizeSheet contact={contact} sheet={anonymizing.sheet} onExport={canExport ? exportInstead : undefined} />
      )}
    </div>
  );
};
