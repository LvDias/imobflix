"use client";

import { Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { FormSheet } from "@/components/shared/form-sheet";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Button } from "@/components/ui/button";
import { useLabels } from "@/features/customers/shared/api/use-labels";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { ItemAction } from "@/features/customers/shared/components/item-options";
import { LabelBadge } from "@/features/customers/shared/components/label-badge";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useLabelWrites, type Label } from "../api/use-label-writes";
import { maxLabels } from "../schemas/label";
import { LabelForm } from "./label-form";
import { usePermissions } from "./page-frame";

const count = (total: number, one: string, many: string) => `${total} ${total === 1 ? one : many}`;

function removalText({ contacts, deals }: Label) {
  if (contacts + deals === 0) return "Nenhum cliente ou negócio usa esta etiqueta.";
  const customers = count(contacts, "cliente", "clientes");
  return `Ela sai de todos os clientes e negócios. Em uso agora: ${customers} e ${count(deals, "negócio", "negócios")}.`;
}

export function LabelsSection() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useLabels();
  const { sheet, show } = useSheet(headingRef);
  const [opened, setOpened] = useState<{ label?: Label; reloads: number }>({ reloads: 0 });
  const { reload, remove, refresh } = useLabelWrites();
  const canManage = usePermissions().includes("customer:write");
  const loaded = query.data !== undefined;
  const total = query.data?.length ?? 0;

  useEffect(() => {
    if (loaded && window.location.hash === "#etiquetas") headingRef.current?.focus();
  }, [loaded]);

  function open(button: HTMLElement, label?: Label) {
    setOpened({ label, reloads: 0 });
    show(button);
  }

  async function onReload() {
    const label = opened.label && (await reload(opened.label.id));
    if (opened.label && !label) sheet.onOpenChange(false);
    else setOpened(({ reloads }) => ({ label, reloads: reloads + 1 }));
  }

  return (
    <RecordSection
      id="etiquetas"
      title="Etiquetas"
      headingRef={headingRef}
      action={
        canManage &&
        loaded &&
        total < maxLabels && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => open(event.currentTarget)}>
            <Plus aria-hidden />
            Nova etiqueta
          </Button>
        )
      }
    >
      <RecordBlock query={query} headingRef={headingRef}>
        {(labels) => (
          <>
            {labels.length === 0 && (
              <p className="text-sm text-muted-foreground">
                Nenhuma etiqueta ainda. Use para separar, por exemplo, lançamentos e revenda.
              </p>
            )}
            {labels.length > 0 && (
              <ul className="divide-y">
                {labels.map((label) => (
                  <LabelRow
                    key={label.id}
                    label={label}
                    canManage={canManage}
                    headingRef={headingRef}
                    onEdit={(button) => open(button, label)}
                    onRemove={() => remove(label.id)}
                    onGone={refresh}
                  />
                ))}
              </ul>
            )}
            {canManage && total >= maxLabels && (
              <p className="text-sm text-muted-foreground">Você chegou a {maxLabels} etiquetas.</p>
            )}
          </>
        )}
      </RecordBlock>
      <FormSheet title={opened.label ? "Editar etiqueta" : "Nova etiqueta"} {...sheet}>
        <LabelForm
          key={`${opened.label?.id} ${opened.reloads}`}
          label={opened.label}
          onReload={onReload}
          onClose={() => sheet.onOpenChange(false)}
        />
      </FormSheet>
    </RecordSection>
  );
}

function LabelRow({
  label,
  canManage,
  headingRef,
  onEdit,
  onRemove,
  onGone,
}: {
  label: Label;
  canManage: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onEdit: (button: HTMLElement) => void;
  onRemove: () => Promise<unknown>;
  onGone: () => Promise<unknown>;
}) {
  const { name } = label;
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();

  async function confirmRemoval() {
    landingRef.current = (rowRef.current && rowAfter(rowRef.current)) ?? headingRef.current;
    const key = `remove-${label.id}`;
    try {
      await answered(key, onRemove());
      toast.success("Etiqueta removida.");
    } catch (error) {
      const next = "confira a lista de etiquetas antes de repetir";
      if (saidDoubt(error, key, `a etiqueta “${name}” foi removida`, next, { hasName: true })) return;
      if (error instanceof ApiError && error.status === 404) {
        await onGone();
        toast.error("Esta etiqueta já foi removida.");
      } else if (error instanceof Error) toast.error(failureText(error));
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center gap-2 py-2">
      <div className="flex min-w-0 flex-1 basis-40 items-center">
        <LabelBadge label={label} />
      </div>
      {canManage && (
        <div className="flex gap-2 md:gap-1 large-text:flex-wrap">
          <ItemAction icon={Pencil} label="Editar" item={name} onClick={(event) => onEdit(event.currentTarget)} />
          <ConfirmDialog
            trigger={<ItemAction icon={Trash2} label="Remover" item={name} />}
            title={`Remover a etiqueta ${name}?`}
            description={removalText(label)}
            confirmLabel="Remover etiqueta"
            onConfirm={() => void confirmRemoval()}
            headingRef={landingRef}
          />
        </div>
      )}
    </li>
  );
}
