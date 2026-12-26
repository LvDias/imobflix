"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useEffectEvent, useId, useRef } from "react";
import { useForm, type UseFormReturn } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { focusNext } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { TermsChanged } from "@/components/shared/terms-watch";
import { textLost } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";

type ItemForm = UseFormReturn<{ text: string }>;
type Item = {
  label: string;
  schema: z.ZodType<{ text: string }, { text: string }>;
  onFailure: (error: unknown) => void;
};

function useItemForm(
  { schema, onFailure }: Pick<Item, "schema" | "onFailure">,
  text: string,
  save: (text: string, form: ItemForm) => Promise<unknown>,
) {
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { text } });
  const submit = form.handleSubmit(async (values) => {
    try {
      await save(values.text, form);
    } catch (error) {
      if (error instanceof ApiError && error.status === 422 && error.detail) {
        form.setError("text", { message: error.detail.message }, { shouldFocus: true });
      } else onFailure(error);
    }
  });
  return {
    form,
    dirty: form.formState.isDirty,
    pending: form.formState.isSubmitting,
    onSubmit: (event: React.FormEvent) => {
      event.preventDefault();
      if (!form.formState.isSubmitting) void submit();
    },
  };
}

export function NewItemForm({
  noun,
  onAdd,
  onAdded,
  ...item
}: Item & { noun: string; onAdd: (text: string) => Promise<unknown>; onAdded: () => void }) {
  const { form, dirty, pending, onSubmit } = useItemForm(item, "", async (text, { reset, setFocus }) => {
    await onAdd(text);
    setFocus("text");
    reset();
    onAdded();
  });
  return (
    <form
      noValidate
      data-typed={dirty || undefined}
      className="flex items-start gap-2 border-t pt-4 large-text:flex-wrap"
      onSubmit={onSubmit}
    >
      <div className="min-w-0 flex-1 large-text:basis-full">
        <FormField label={item.label} error={form.formState.errors.text?.message}>
          {(control) => <Input {...control} {...form.register("text")} autoComplete="off" readOnly={pending} />}
        </FormField>
        <TermsChanged dirty={dirty} />
      </div>
      <Button
        type="submit"
        variant="outline"
        className="mt-7 h-11 large-text:mt-0 aria-disabled:opacity-50 md:h-9"
        aria-disabled={pending}
      >
        Adicionar <span className="sr-only">{noun}</span>
      </Button>
    </form>
  );
}

export function EditItemForm({
  text,
  removed,
  changed,
  onSave,
  onClose,
  ...item
}: Item & {
  text: string;
  removed: string;
  changed: string;
  onSave: (text: string) => Promise<unknown>;
  onClose: () => void;
}) {
  // One notice, whether the save or the list finds it first.
  const notice = useId();
  const warn = (reason: string) => toast.warning(`${reason} ${textLost}`, { ...lastingNotice, id: notice });
  const { form, dirty, pending, onSubmit } = useItemForm(item, text, async (typed) => {
    try {
      if (typed !== text) await onSave(typed);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) return warn(removed);
      if (!(error instanceof ApiError && error.status === 409)) throw error;
      warn(changed);
    }
    onClose();
  });
  const formRef = useRef<HTMLFormElement>(null);
  // Leaving the page takes the section too, and says nothing.
  const warnIfRemoved = useEffectEvent((row: Element, section: Element | null) => {
    if (!row.isConnected && section?.isConnected && form.getValues("text").trim() !== text) warn(removed);
  });
  useEffect(() => {
    const row = formRef.current?.closest("li");
    const section = row?.closest("section") ?? null;
    return () => {
      if (!row) return;
      focusNext(null, row.querySelector<HTMLElement>("[data-edit]"));
      warnIfRemoved(row, section);
    };
  }, []);
  return (
    <form
      ref={formRef}
      noValidate
      data-typed={dirty || undefined}
      className="space-y-3"
      onSubmit={onSubmit}
      onKeyDown={(event) => {
        if (event.key === "Escape") onClose();
      }}
    >
      <FormField label={item.label} error={form.formState.errors.text?.message}>
        {(control) => <Input {...control} {...form.register("text")} autoComplete="off" autoFocus />}
      </FormField>
      <TermsChanged dirty={dirty} />
      <div className="flex gap-2 large-text:flex-wrap">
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
