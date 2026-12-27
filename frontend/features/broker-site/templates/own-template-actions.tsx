"use client";

import { Copy, Pencil, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, isStale } from "@/components/shared/failure-text";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { changeNotSaved } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";
import { useDeleteTemplate, type OwnTemplate } from "./api";

// Also under the name, on a phone: the thumbnails are two in a row.
const action = "h-11 w-full justify-start md:h-9";

export function OwnTemplateActions({
  template,
  isInUse,
  isFull,
  headingRef,
  onEdit,
  onDuplicate,
}: {
  template: OwnTemplate;
  isInUse: boolean;
  isFull: boolean;
  // Where the focus goes after the deletion.
  headingRef: React.RefObject<HTMLElement | null>;
  onEdit: (opener: HTMLElement) => void;
  onDuplicate: (opener: HTMLElement) => void;
}) {
  const id = useId();
  const [showsMore, setShowsMore] = useState(false);
  const { mutateAsync, isPending } = useDeleteTemplate();
  const { name } = template;
  const doubt = `delete-${template.id}`;
  const about = <span className="sr-only"> {name}</span>;

  const erase = async () => {
    if (isPending) return;
    try {
      await mutateAsync(template);
      dropDoubt(doubt);
      toast.success("Modelo apagado.");
      headingRef.current?.focus();
    } catch (error) {
      if (!(error instanceof Error)) throw error;
      if (saidDoubt(error, doubt, "o modelo foi apagado", "confira na lista antes de repetir")) return;
      toast.error(isStale(error) ? changeNotSaved : failureText(error));
    }
  };

  return (
    <div className="mt-2 space-y-2">
      <Button variant="outline" className="h-auto min-h-11 w-full whitespace-normal md:min-h-9" aria-expanded={showsMore} aria-controls={id} onClick={() => setShowsMore(!showsMore)}>
        <span>Mais ações{about}</span>
      </Button>
      <div id={id} hidden={!showsMore} className="space-y-2">
        <Button variant="ghost" className={action} onClick={(event) => onEdit(event.currentTarget)}>
          <Pencil aria-hidden />
          Editar{about}
        </Button>
        {!isFull && (
          <Button variant="ghost" className={action} onClick={(event) => onDuplicate(event.currentTarget)}>
            <Copy aria-hidden />
            Duplicar{about}
          </Button>
        )}
        <ConfirmDialog
          trigger={
            <Button variant="ghost" className={`${action} aria-disabled:opacity-50`} aria-disabled={isPending}>
              <Trash2 aria-hidden />
              {isPending ? "Apagando…" : "Apagar"}
              {about}
            </Button>
          }
          title={`Apagar o modelo ${name}?`}
          description={`${isInUse ? "O seu site continua como está. " : ""}Não dá para desfazer.`}
          confirmLabel="Apagar"
          onConfirm={() => void erase()}
          headingRef={headingRef}
        />
      </div>
    </div>
  );
}
