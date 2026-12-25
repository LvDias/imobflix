"use client";

import { createContext, useContext, useState } from "react";
import { Button } from "@/components/ui/button";
import { useErasures, type ErasureTarget } from "../api/use-erasures";
import { useIsInAgency } from "../api/use-ownership";
import { AskErasureSheet } from "./ask-erasure-sheet";
import type { documentKindLabels } from "./document-upload";
import { erasedItem } from "./erasure-status";
import { useCanManagePrivacy, useCanSeeDocuments } from "./identity-fields";
import type { Person } from "./privacy-slots";
import { useLostDocuments } from "./use-lost-documents";
import { useSheet } from "./use-sheet";

export type ErasableItem = {
  contact: Person;
  target: ErasureTarget;
  documentKind?: keyof typeof documentKindLabels;
};
type AskErasure = (item: ErasableItem, opener: HTMLElement | null) => void;

const AskErasureContext = createContext<AskErasure | undefined>(undefined);

// Undefined for who cannot ask: only owner and admin, in an agency.
export const useAskErasure = () => useContext(AskErasureContext);

const nameOf = ({ target, documentKind }: ErasableItem) => erasedItem({ ...target, document_kind: documentKind });

// The sheet belongs to the page: the form or the row where it starts may go away.
export function AskErasureProvider({
  brokerId,
  headingRef,
  children,
}: {
  brokerId?: string;
  headingRef: React.RefObject<HTMLElement | null>;
  children: React.ReactNode;
}) {
  const control = useSheet(headingRef);
  const [item, setItem] = useState<ErasableItem>();
  const canManage = useCanManagePrivacy();
  const inAgency = useIsInAgency();
  // The request for a file goes away with the files.
  const isOfFile = item !== undefined && "document_id" in item.target;
  const canSeeDocuments = useCanSeeDocuments();
  const { open, onOpenChange } = control.sheet;
  const onTyped = useLostDocuments({ open: open && isOfFile, onOpenChange });
  function ask(next: ErasableItem, opener: HTMLElement | null) {
    setItem(next);
    control.show(opener ?? document.body);
    if (!opener) control.landOn(() => null);
  }
  return (
    <AskErasureContext value={canManage && inAgency ? ask : undefined}>
      {children}
      {item && (!isOfFile || canSeeDocuments) && (
        <AskErasureSheet
          contact={item.contact}
          brokerId={brokerId}
          item={{ target: item.target, name: nameOf(item) }}
          control={control}
          onTyped={onTyped}
        />
      )}
    </AskErasureContext>
  );
}

export function AskErasureButton({ item, onClick }: { item: ErasableItem; onClick: () => void }) {
  const { data } = useErasures({ contact_id: item.contact.id, status: "open" });
  const { target } = item;
  const isAsked = data?.data.some((request) =>
    "block" in target ? request.block === target.block : request.document_id === target.document_id,
  );
  if (isAsked) return null;
  return (
    <Button type="button" variant="outline" className="h-11 text-foreground md:h-9" onClick={onClick}>
      Pedir para apagar {nameOf(item)}
    </Button>
  );
}
