"use client";

import { cn } from "cn";
import { ArrowDown, ArrowUp, Pencil, Trash2 } from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { giveFocusBack } from "@/components/shared/lasting-notice";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { focusNext, rowAfter, useLandingAfterRow } from "@/components/shared/focus-next";
import { EditItemForm, NewItemForm } from "@/features/customers/shared/components/item-forms";
import { ItemAction, ItemOptions } from "@/features/customers/shared/components/item-options";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useChecklist, type ChecklistItem } from "../api/use-checklist";
import { itemSchema } from "../schemas/deal";

const maxItems = 50;

const removed = "Este item já foi removido.";
const changed = "Este item mudou em outro lugar. A lista já mostra a versão atual.";

function reportFailure(error: unknown) {
  if (!(error instanceof Error)) return;
  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 404) toast.error(removed);
  else if (status === 409) toast.error(changed);
  else toast.error(failureText(error));
}

// Adding has no code against repeating. The list is read again before this is said.
const reportAdding = (what: string, next: string) => (error: unknown) =>
  error instanceof Error && isUnconfirmed(error) ? void toast.error(maybeDone(error, what, next)) : reportFailure(error);

export function ChecklistSection({ dealId, ...section }: { id: string; title: string; dealId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [message, setMessage] = useState("");
  const { query, change, add, remove } = useChecklist(dealId);
  const items = query.data;
  const done = items?.filter((item) => item.done).length;

  async function move(item: ChecklistItem, by: 1 | -1, button: HTMLElement) {
    try {
      const { position, total } = await change({ id: item.id, by });
      setMessage(`${item.text}, posição ${position} de ${total}.`);
      requestAnimationFrame(() => {
        focusNext(null, button);
      });
    } catch (error) {
      reportFailure(error);
    }
  }

  async function removeItem(item: ChecklistItem, row: HTMLElement) {
    const target = rowAfter(row) ?? headingRef.current;
    try {
      const removed = await remove(item.id);
      focusNext(row, target);
      toast.success("Item removido.", {
        duration: 10_000,
        action: {
          label: "Desfazer",
          onClick: () => {
            giveFocusBack();
            void add(removed).catch(reportAdding("o item voltou", "confira a lista"));
          },
        },
      });
    } catch (error) {
      reportFailure(error);
    }
  }

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        items && items.length > 0 ? (
          <p className="text-sm text-muted-foreground tabular-nums">
            {done} de {items.length}
          </p>
        ) : undefined
      }
    >
      <RecordBlock query={query} headingRef={headingRef}>
        {(items) => (
          <>
            {items.length === 0 && <p className="text-sm text-muted-foreground">Nenhum item ainda.</p>}
            {items.length > 0 && (
              <ul className="divide-y">
                {items.map((item, index) => (
                  <ItemRow
                    key={item.id}
                    item={item}
                    headingRef={headingRef}
                    isFirst={index === 0}
                    isLast={index === items.length - 1}
                    onTick={(done) => void change({ id: item.id, done }).catch(reportFailure)}
                    onRename={(text, seen) => change({ id: item.id, text, seen })}
                    onMove={(by, button) => void move(item, by, button)}
                    onRemove={(row) => void removeItem(item, row)}
                  />
                ))}
              </ul>
            )}
            <p role="status" className="sr-only">
              {message}
            </p>
            {items.length < maxItems ? (
              <NewItemForm
                label="Novo item"
                noun="item"
                schema={itemSchema}
                onFailure={reportAdding("o item foi adicionado", "confira a lista antes de repetir")}
                onAdd={(text) => add({ text })}
                onAdded={() => {
                  if (items.length + 1 >= maxItems) headingRef.current?.focus();
                }}
              />
            ) : (
              <p className="text-sm text-muted-foreground">A lista chegou a {maxItems} itens.</p>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function ItemRow({
  item,
  headingRef,
  isFirst,
  isLast,
  onTick,
  onRename,
  onMove,
  onRemove,
}: {
  item: ChecklistItem;
  headingRef: React.RefObject<HTMLElement | null>;
  isFirst: boolean;
  isLast: boolean;
  onTick: (done: boolean) => void;
  onRename: (text: string, seen: ChecklistItem) => Promise<unknown>;
  onMove: (by: 1 | -1, button: HTMLElement) => void;
  onRemove: (row: HTMLElement) => void;
}) {
  const { text, done } = item;
  const id = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  useLandingAfterRow(rowRef, headingRef);
  const [showsOptions, setShowsOptions] = useState(false);
  const [editing, setEditing] = useState<ChecklistItem>();

  if (editing) {
    return (
      <li ref={rowRef} tabIndex={-1} className="py-3">
        <EditItemForm
          label="Texto do item"
          schema={itemSchema}
          text={editing.text}
          removed={removed}
          changed={changed}
          onSave={(typed) => onRename(typed, editing)}
          onFailure={reportFailure}
          onClose={() => setEditing(undefined)}
        />
      </li>
    );
  }
  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center gap-x-2 py-1">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <Checkbox id={id} checked={done} onCheckedChange={(checked) => onTick(checked === true)} />
        <Label
          htmlFor={id}
          className={cn("min-h-11 min-w-0 flex-1 font-normal wrap-anywhere", done && "text-muted-foreground line-through")}
        >
          {text}
        </Label>
      </div>
      <ItemOptions item={text} open={showsOptions} onOpenChange={setShowsOptions}>
        <ItemAction data-edit icon={Pencil} label="Editar" item={text} onClick={() => setEditing(item)} />
        <ItemAction icon={ArrowUp} label="Subir" item={text} disabled={isFirst} onClick={(event) => onMove(-1, event.currentTarget)} />
        <ItemAction icon={ArrowDown} label="Descer" item={text} disabled={isLast} onClick={(event) => onMove(1, event.currentTarget)} />
        <ItemAction
          icon={Trash2}
          label="Remover"
          item={text}
          onClick={() => {
            if (rowRef.current) onRemove(rowRef.current);
          }}
        />
      </ItemOptions>
    </li>
  );
}
