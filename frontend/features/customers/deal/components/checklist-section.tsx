"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { cn } from "cn";
import { ArrowDown, ArrowUp, Ellipsis, Pencil, Trash2, type LucideIcon } from "lucide-react";
import { useId, useRef, useState } from "react";
import { useForm, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { focusNext, rowAfter } from "@/features/customers/shared/components/focus-next";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useChecklist, type ChecklistItem } from "../api/use-checklist";
import { itemSchema } from "../schemas/deal";

const maxItems = 50;

function reportFailure(error: unknown) {
  if (!(error instanceof Error)) return;
  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 404) toast.error("Este item já foi removido.");
  else if (status === 409) toast.error("Este item foi alterado por outra pessoa. A lista já mostra a versão atual.");
  else toast.error(failureText(error));
}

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
        if (button.isConnected && document.activeElement === document.body) button.focus();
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
        action: { label: "Desfazer", onClick: () => void add(removed).catch(reportFailure) },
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
              <NewItem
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

type ItemForm = UseFormReturn<{ text: string }>;

function useItemForm(text: string, save: (text: string, form: ItemForm) => Promise<unknown>) {
  const form = useForm({ resolver: zodResolver(itemSchema), defaultValues: { text } });
  const submit = form.handleSubmit(async (values) => {
    try {
      await save(values.text, form);
    } catch (error) {
      if (error instanceof ApiError && error.status === 422 && error.detail) {
        form.setError("text", { message: error.detail.message }, { shouldFocus: true });
      } else reportFailure(error);
    }
  });
  return {
    form,
    pending: form.formState.isSubmitting,
    onSubmit: (event: React.FormEvent) => {
      event.preventDefault();
      if (!form.formState.isSubmitting) void submit();
    },
  };
}

function NewItem({ onAdd, onAdded }: { onAdd: (text: string) => Promise<unknown>; onAdded: () => void }) {
  const { form, pending, onSubmit } = useItemForm("", async (text, { reset, setFocus }) => {
    await onAdd(text);
    setFocus("text");
    reset();
    onAdded();
  });
  return (
    <form noValidate className="flex items-start gap-2 border-t pt-4" onSubmit={onSubmit}>
      <div className="min-w-0 flex-1">
        <FormField label="Novo item" error={form.formState.errors.text?.message}>
          {(control) => <Input {...control} {...form.register("text")} autoComplete="off" readOnly={pending} />}
        </FormField>
      </div>
      <Button
        type="submit"
        variant="outline"
        className="mt-7 h-11 aria-disabled:opacity-50 md:h-9"
        aria-disabled={pending}
      >
        Adicionar <span className="sr-only">item</span>
      </Button>
    </form>
  );
}

function ItemRow({
  item,
  isFirst,
  isLast,
  onTick,
  onRename,
  onMove,
  onRemove,
}: {
  item: ChecklistItem;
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
  const [showsOptions, setShowsOptions] = useState(false);
  const [editing, setEditing] = useState<ChecklistItem>();

  function closeEditing() {
    setEditing(undefined);
    requestAnimationFrame(() => rowRef.current?.querySelector<HTMLElement>("[data-edit]")?.focus());
  }

  if (editing) {
    return (
      <li ref={rowRef} tabIndex={-1} className="py-3">
        <RenameItem text={editing.text} onSave={(typed) => onRename(typed, editing)} onClose={closeEditing} />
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
      <Button
        variant="outline"
        size="icon"
        className="size-11 md:hidden"
        aria-label={`Opções de ${text}`}
        aria-expanded={showsOptions}
        aria-controls={`${id}-options`}
        onClick={() => setShowsOptions(!showsOptions)}
      >
        <Ellipsis aria-hidden />
      </Button>
      <div
        id={`${id}-options`}
        className={cn("max-md:grid max-md:w-full max-md:grid-cols-2 max-md:gap-2 max-md:py-2 md:flex md:gap-1", !showsOptions && "max-md:hidden")}
      >
        <ItemAction data-edit icon={Pencil} label="Editar" item={text} onPress={() => setEditing(item)} />
        <ItemAction icon={ArrowUp} label="Subir" item={text} disabled={isFirst} onPress={(button) => onMove(-1, button)} />
        <ItemAction icon={ArrowDown} label="Descer" item={text} disabled={isLast} onPress={(button) => onMove(1, button)} />
        <ItemAction
          icon={Trash2}
          label="Remover"
          item={text}
          onPress={() => {
            if (rowRef.current) onRemove(rowRef.current);
          }}
        />
      </div>
    </li>
  );
}

function ItemAction({
  icon: Icon,
  label,
  item,
  disabled = false,
  onPress,
  ...props
}: {
  icon: LucideIcon;
  label: string;
  item: string;
  disabled?: boolean;
  onPress: (button: HTMLElement) => void;
}) {
  return (
    <Button
      {...props}
      variant="outline"
      title={label}
      aria-label={`${label} ${item}`}
      aria-disabled={disabled}
      className="h-11 aria-disabled:opacity-50 md:size-9 md:p-0"
      onClick={(event) => {
        if (!disabled) onPress(event.currentTarget);
      }}
    >
      <Icon aria-hidden />
      <span className="md:hidden">{label}</span>
    </Button>
  );
}

function RenameItem({
  text,
  onSave,
  onClose,
}: {
  text: string;
  onSave: (text: string) => Promise<unknown>;
  onClose: () => void;
}) {
  const { form, pending, onSubmit } = useItemForm(text, async (typed) => {
    try {
      if (typed !== text) await onSave(typed);
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 409)) throw error;
      reportFailure(error);
    }
    onClose();
  });
  return (
    <form
      noValidate
      className="space-y-3"
      onSubmit={onSubmit}
      onKeyDown={(event) => {
        if (event.key === "Escape") onClose();
      }}
    >
      <FormField label="Texto do item" error={form.formState.errors.text?.message}>
        {(control) => <Input {...control} {...form.register("text")} autoComplete="off" autoFocus />}
      </FormField>
      <div className="flex gap-2">
        <Button type="submit" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={pending}>
          {pending ? "Salvando…" : "Salvar"}
        </Button>
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onClose}>
          Cancelar
        </Button>
      </div>
    </form>
  );
}
