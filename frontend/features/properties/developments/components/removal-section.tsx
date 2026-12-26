"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { useBackToList } from "@/components/shared/back-to-list";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { changeNotSaved, notFoundText } from "@/components/shared/messages";
import { RecordSection } from "@/components/shared/record-section";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useDevelopmentWrites, type Development } from "../api/use-developments";

export function RemovalSection({
  development,
  ...section
}: {
  id: string;
  title: string;
  development: Development;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { reload, remove } = useDevelopmentWrites();
  const { leave } = useBackToList("/imoveis/empreendimentos");
  const [removing, setRemoving] = useState(false);

  async function confirmRemoval() {
    setRemoving(true);
    try {
      await remove(development);
    } catch (error) {
      const status = error instanceof ApiError ? error.status : undefined;
      if (status !== 404) {
        if (status === 409) await reload(development.id).catch(() => {});
        if (error instanceof Error) toast.error(status === 409 ? changeNotSaved : failureText(error));
        setRemoving(false);
        return;
      }
      // The page finds out too, and keeps nothing of it for whoever comes back.
      await reload(development.id).catch(() => {});
      toast.warning(notFoundText("este empreendimento"), lastingNotice);
      return leave();
    }
    toast.success("Empreendimento removido.");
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
            {removing ? "Removendo…" : "Remover empreendimento"}
          </Button>
        }
        title={`Remover ${development.name}?`}
        // Without a number: there may be deals that this person does not see.
        description="Ele sai da lista com as plantas, as tabelas e as imagens. Você pode restaurar depois em Empreendimentos removidos. Os negócios ligados continuam, com o texto que já têm."
        confirmLabel="Remover empreendimento"
        onConfirm={() => void confirmRemoval()}
        headingRef={headingRef}
      />
    </RecordSection>
  );
}
