"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { useBackToList } from "@/components/shared/back-to-list";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { changeNotSaved } from "@/components/shared/messages";
import { RecordSection } from "@/components/shared/record-section";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { usePropertyWrites, type Property } from "../../shared/api/use-properties";

export function RemovalSection({ property, ...section }: { id: string; title: string; property: Property }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { reload, remove } = usePropertyWrites();
  const { leave } = useBackToList("/imoveis");
  const [removing, setRemoving] = useState(false);

  async function confirmRemoval() {
    setRemoving(true);
    try {
      await remove(property);
    } catch (error) {
      const status = error instanceof ApiError ? error.status : undefined;
      if (status !== 404) {
        if (status === 409) await reload(property.id).catch(() => {});
        if (error instanceof Error) toast.error(status === 409 ? changeNotSaved : failureText(error));
        setRemoving(false);
        return;
      }
    }
    toast.success("Imóvel removido.");
    leave();
  }

  return (
    <RecordSection {...section} headingRef={headingRef}>
      <ConfirmDialog
        trigger={
          <Button
            variant="outline"
            className="h-11 w-fit text-destructive aria-disabled:opacity-50 md:h-9"
            aria-disabled={removing}
            onClick={(event) => {
              if (removing) event.preventDefault();
            }}
          >
            {removing ? "Removendo…" : "Remover imóvel"}
          </Button>
        }
        title={`Remover ${property.code}?`}
        description="Ele sai da lista e da busca. Você pode restaurar depois em Imóveis removidos."
        confirmLabel="Remover imóvel"
        onConfirm={() => void confirmRemoval()}
        headingRef={headingRef}
      />
    </RecordSection>
  );
}
