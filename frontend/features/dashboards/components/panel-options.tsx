import { useRef, useState } from "react";
import { toast } from "sonner";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useAfterSuccess, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useForgetPanel, useRemovePanel, useSavePanel, type Panel, type Sending } from "../api/use-saved-panel";
import { longestName, oneLine } from "../panels";

const isGone = (error: unknown) => error instanceof ApiError && error.status === 404;

type Props = {
  panels: Panel[];
  panel: Panel;
  isFirst: boolean;
  onReload: () => Promise<unknown>;
  onSaved: (panel: Panel, opensFirst: boolean) => void;
  onRemoved: () => void;
};

export function PanelOptions({ onSaved, onRemoved, onLand, ...props }: Props & { onLand: () => void }) {
  const [open, setOpen] = useState(false);
  const isRemoved = useRef(false);
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    <FormSheet
      title="Opções do painel"
      open={open}
      startsAtTitle
      titleRef={titleRef}
      onOpenChange={setOpen}
      onCloseAutoFocus={(event) => {
        if (!isRemoved.current) return;
        isRemoved.current = false;
        event.preventDefault();
        onLand();
      }}
      trigger={
        <Button variant="outline" className="h-11 md:h-9">
          <span>
            Opções<span className="sr-only"> do painel</span>
          </span>
        </Button>
      }
    >
      <OptionsForm
        {...props}
        titleRef={titleRef}
        onSaved={(...saved) => {
          setOpen(false);
          onSaved(...saved);
        }}
        onRemoved={() => {
          isRemoved.current = true;
          setOpen(false);
          onRemoved();
        }}
      />
    </FormSheet>
  );
}

function OptionsForm({ panels, panel, isFirst, titleRef, onReload, onSaved, onRemoved }: Props & { titleRef: React.RefObject<HTMLHeadingElement | null> }) {
  // The one of when the sheet opened, whatever the address says after.
  const [start] = useState({ panel, isFirst, isAlone: panels.length === 1 });
  // Read again meanwhile, it is the newer one that takes the name, and only a name that the person changed.
  const base = panels.find(({ id }) => id === start.panel.id) ?? start.panel;
  // The server saves no panel with a card that it does not read.
  const isFixed = base.cards.some(({ kind }) => kind === "unknown");
  const [name, setName] = useState(start.panel.name);
  const [opensFirst, setOpensFirst] = useState(false);
  const [isTried, setTried] = useState(false);
  const nameRef = useRef<HTMLInputElement>(null);
  const sending = useRef<Sending>({ lost: [] });
  const saving = useSavePanel();
  const removing = useRemovePanel();
  const forget = useForgetPanel();
  const isBusy = saving.isPending || removing.isPending;
  const lateFailure = useLateFailure(undefined, { recordId: start.panel.id });
  const rereadAfter = useRereadAfterDoubt(onReload);
  const afterSuccess = useAfterSuccess();
  const { closed, onClosed } = useWhenClosed();

  async function submit() {
    if (isBusy) return;
    setTried(true);
    const clean = oneLine(name);
    if (!clean) return nameRef.current?.focus();
    removing.reset();
    let saved = base;
    const isRenamed = clean !== oneLine(start.panel.name) && clean !== base.name;
    if (isRenamed || sending.current.lost.length > 0) {
      try {
        saved = await saving.mutateAsync({ base, name: clean, cards: base.cards, sending: sending.current });
      } catch (error) {
        if (isGone(error)) {
          lateFailure.answered();
          toast.error("Este painel foi excluído em outro lugar.");
          return leaveErased();
        }
        rereadAfter(error);
        return void lateFailure(error);
      }
      lateFailure.answered();
    }
    toast.success("Painel salvo.");
    const end = () => onSaved(saved, opensFirst);
    afterSuccess(end, end);
  }

  async function remove() {
    if (isBusy) return;
    // Its answer may come while the question is still leaving, and the question would take the focus back.
    await closed();
    saving.reset();
    try {
      await removing.mutateAsync(start.panel.id);
    } catch (error) {
      rereadAfter(error);
      return void lateFailure(error);
    }
    lateFailure.answered();
    toast.success("Painel excluído.");
    leaveErased();
  }

  function leaveErased() {
    afterSuccess(onRemoved, onRemoved);
    void forget(start.panel.id);
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      {saving.error && !isGone(saving.error) && (
        <SaveFailure
          key={saving.submittedAt}
          error={saving.error}
          staleText="Nada foi salvo: este painel mudou em outro lugar."
          keepsTyped
          unconfirmed={maybeDone(saving.error, "o painel foi salvo", "toque de novo em Salvar")}
          onReload={async () => {
            await onReload();
            saving.reset();
            nameRef.current?.focus();
          }}
        />
      )}
      {removing.error && (
        <SaveFailure key={removing.submittedAt} error={removing.error} unconfirmed={maybeDone(removing.error, "o painel foi excluído", "toque de novo em Excluir painel")} />
      )}
      <FormField
        label="Nome"
        help={isFixed ? "Este painel tem um cartão de uma versão mais nova. Para mudar o nome, tire esse cartão em Editar painel." : undefined}
        error={isTried && !oneLine(name) ? "Dê um nome ao painel." : undefined}
      >
        {(control) => <Input {...control} ref={nameRef} readOnly={isFixed} autoComplete="off" maxLength={longestName} value={name} onChange={(event) => setName(event.target.value)} />}
      </FormField>
      {!start.isAlone &&
        (start.isFirst ? (
          <p className="text-sm text-muted-foreground">Este é o painel que abre primeiro neste aparelho.</p>
        ) : (
          <CheckboxRow
            label="Abrir este painel primeiro"
            hint="Vale neste aparelho, quando você entra em Painel."
            checked={opensFirst}
            onCheckedChange={(checked) => setOpensFirst(checked === true)}
          />
        ))}
      <div className="border-t pt-6">
        <ConfirmDialog
          trigger={
            <Button type="button" variant="outline" className="h-11 text-destructive md:h-9" aria-disabled={isBusy}>
              {removing.isPending ? "Excluindo…" : "Excluir painel"}
            </Button>
          }
          title={`Excluir “${start.panel.name}”?`}
          description={`Os cartões e as fórmulas deste painel são apagados, e não dá para desfazer. Os números do Financeiro e dos negócios continuam como estão.${start.isAlone ? " Sem outro painel seu, volta o painel pronto." : ""}`}
          confirmLabel="Excluir"
          onConfirm={() => void remove()}
          onClosed={onClosed}
          headingRef={titleRef}
        />
      </div>
      <FormSheetFooter dirty={name !== start.panel.name || opensFirst} pending={saving.isPending} />
    </form>
  );
}
