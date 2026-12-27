import { useRef, useState } from "react";
import { Plus } from "lucide-react";
import { toast } from "sonner";
import { BlockField } from "@/components/shared/block-field";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useAfterSuccess, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useCreditCards } from "../api/use-dashboard";
import { useSavePanel, type Panel, type Sending } from "../api/use-saved-panel";
import type { Card } from "../catalog";
import { copyOf, freeName, longestName, maxPanels, oneLine } from "../panels";
import { arrangementsOf } from "../ready-panel";
import { nameOf } from "../texts";
import type { Book } from "./card-form";
import { PanelExample } from "./chart-example";

type Props = {
  panels: Panel[];
  // The open one, which may be copied. Null while it is the ready one, which is among the arrangements.
  panel: Panel | null;
  sees: { seesDeals: boolean; seesProperties: boolean; seesRentals: boolean };
  books: Book[];
  bookId?: string;
  onReload: () => Promise<unknown>;
  onCreated: (panel: Panel) => void;
};

export function NewPanel({ onCreated, onLand, ...props }: Props & { onLand: () => void }) {
  const [open, setOpen] = useState(false);
  const isCreated = useRef(false);
  return (
    <FormSheet
      title="Novo painel"
      open={open}
      startsAtTitle
      onOpenChange={setOpen}
      onCloseAutoFocus={(event) => {
        if (!isCreated.current) return;
        isCreated.current = false;
        event.preventDefault();
        onLand();
      }}
      trigger={
        <Button variant="outline" className="h-11 md:h-9">
          <Plus aria-hidden />
          Novo painel
        </Button>
      }
    >
      <NewPanelForm
        {...props}
        onCreated={(panel) => {
          isCreated.current = true;
          setOpen(false);
          onCreated(panel);
        }}
      />
    </FormSheet>
  );
}

function NewPanelForm({ panels, panel, sees, books, bookId: bookInUse, onReload, onCreated }: Props) {
  // As they were when the sheet opened: the list already has the new panel while the sheet leaves.
  const [{ before, source }] = useState({ before: panels, source: panel });
  const [bookId, setBookId] = useState(bookInUse);
  const [chosen, setChosen] = useState<string>();
  const [typed, setTyped] = useState<string>();
  const [isTried, setTried] = useState(false);
  const nameRef = useRef<HTMLInputElement>(null);
  const sending = useRef<Sending>({ lost: [] });
  const saving = useSavePanel();
  const lateFailure = useLateFailure();
  const rereadAfter = useRereadAfterDoubt(onReload);
  const afterSuccess = useAfterSuccess();
  const creditCards = useCreditCards(bookId);
  // Until it comes, nobody knows whether the arrangement has the invoice.
  const isReadingCredit = Boolean(bookId) && creditCards.isPending;

  const starts: { label: string; name: string; cards: Card[] }[] = [
    ...arrangementsOf({ ...sees, bookId, creditCards: creditCards.data }).map((each) => ({ ...each, label: each.name })),
    ...(source ? [{ label: "Cópia deste painel", name: `Cópia de ${source.name}`, cards: copyOf(source.cards) }] : []),
    { label: "Vazio", name: "Meu painel", cards: [] },
  ];
  const start = starts.find(({ label }) => label === chosen) ?? starts[0];
  const isCopy = start.label === "Cópia deste painel";
  const name = typed ?? freeName(start.name, before.map((each) => each.name));
  const error = isTried && !oneLine(name) ? "Dê um nome ao painel." : undefined;

  if (before.length >= maxPanels) return <p className="text-sm">Você já tem {maxPanels} painéis, que é o máximo. Exclua um para criar outro.</p>;

  async function submit() {
    if (saving.isPending || isReadingCredit) return;
    setTried(true);
    if (!oneLine(name)) return nameRef.current?.focus();
    let created: Panel;
    try {
      created = await saving.mutateAsync({ base: null, name: oneLine(name), cards: start.cards, sending: sending.current });
    } catch (error) {
      rereadAfter(error);
      return void lateFailure(error);
    }
    lateFailure.answered();
    toast.success("Painel criado.");
    const end = () => onCreated(created);
    afterSuccess(end, end);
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
      {saving.error && (
        <SaveFailure key={saving.submittedAt} error={saving.error} unconfirmed={maybeDone(saving.error, "o painel foi criado", "toque de novo em Criar painel")} />
      )}
      <BlockField
        legend="Começar com"
        name="start"
        chosen={start.label}
        onChange={(event) => setChosen(event.target.value)}
        groups={[{ options: starts.map(({ label, cards }) => ({ value: label, label, drawing: <PanelExample cards={cards} /> })) }]}
      />
      <p className="text-sm wrap-anywhere text-muted-foreground">
        {start.cards.length > 0 ? `Vem com: ${start.cards.map(nameOf).join(", ")}. Depois, mude o que quiser em Editar painel.` : "Sem nenhum cartão. Você põe os que quiser em Editar painel."}
      </p>
      {books.length > 1 && !isCopy && start.cards.some(({ filter }) => filter?.book_id) && (
        <FormField label="Livro">
          {(control) => (
            <NativeSelect {...control} value={bookId} onChange={(event) => setBookId(event.target.value)}>
              {books.map(({ id, name }) => (
                <NativeSelectOption key={id} value={id}>
                  {name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      <FormField label="Nome" error={error}>
        {(control) => <Input {...control} ref={nameRef} autoComplete="off" maxLength={longestName} value={name} onChange={(event) => setTyped(event.target.value)} />}
      </FormField>
      <FormSheetFooter
        dirty={typed !== undefined}
        pending={saving.isPending || isReadingCredit}
        isChecking={!saving.isPending}
        pendingLabel={saving.isPending ? "Criando…" : "Carregando…"}
      >
        Criar painel
      </FormSheetFooter>
    </form>
  );
}
