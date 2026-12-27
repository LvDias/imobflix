"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { useBackToList } from "@/components/shared/back-to-list";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { isUnconfirmed, useSheetPlace } from "@/components/shared/form-sheet";
import { dropDoubt, lastingNotice, saidDoubt } from "@/components/shared/lasting-notice";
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
  const placeOf = useSheetPlace();
  const [removing, setRemoving] = useState(false);

  // Not when the page was already left: the address is of another one.
  const goBack = () => void (placeOf() !== "hidden" && leave());

  async function confirmRemoval() {
    setRemoving(true);
    try {
      await remove(development);
    } catch (error) {
      if (!(error instanceof Error)) return setRemoving(false);
      const status = error instanceof ApiError ? error.status : undefined;
      const isLost = isUnconfirmed(error);
      let isGone = status === 404;
      // The page finds out too, and keeps nothing of one that is gone for whoever comes back.
      if (isGone || isLost || status === 409) {
        await reload(development.id).catch((failure: unknown) => {
          isGone ||= failure instanceof ApiError && failure.status === 404;
        });
      }
      if (!isGone) {
        const isSaid = saidDoubt(error, development.id, "o empreendimento foi removido", "confira o empreendimento antes de repetir");
        if (!isSaid) toast.error(status === 409 ? changeNotSaved : failureText(error));
        setRemoving(false);
        return;
      }
      dropDoubt(development.id);
      toast.warning(notFoundText("este empreendimento"), lastingNotice);
      return goBack();
    }
    dropDoubt(development.id);
    toast.success("Empreendimento removido.");
    goBack();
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
        description="Ele sai da lista com as plantas, as tabelas, as imagens e os arquivos. Você pode restaurar depois em Empreendimentos removidos. Se algum arquivo tem dados de cliente, remova o arquivo antes: apagar o cliente não o apaga. Os negócios ligados continuam, com o texto que já têm."
        confirmLabel="Remover empreendimento"
        onConfirm={() => void confirmRemoval()}
        headingRef={headingRef}
      />
    </RecordSection>
  );
}
