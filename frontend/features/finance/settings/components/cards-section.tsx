"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { CreditCard } from "lucide-react";
import { useForm } from "react-hook-form";
import { EmptyState } from "@/components/shared/empty-state";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { cardDays } from "../../cards/components/texts";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Card } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { removeCard, saveCard } from "../api/records";
import { cardSchema } from "../schemas/settings";
import { lastDigitsHelp } from "./accounts-section";
import { ExternalReference } from "../../shared/components/external-reference";
import { removalOf } from "./removal";
import { NewButton, Row, RowButton, Rows, RowsSkeleton } from "../../shared/components/rows";
import { TextField } from "../../shared/components/text-field";

type Props = { book: Book; headingRef: HeadingRef };

export function CardsSection({ book, headingRef }: Props) {
  const sheet = { description: `Livro: ${bookLabel(book)}`, headingRef };
  return (
    <FinanceBlock
      query={useCatalog(book.id)}
      errorText="Não foi possível carregar os ajustes."
      skeleton={<RowsSkeleton />}
    >
      {({ cards, ids_with_entries }) => (
        <div className="space-y-4">
          <RecordSheet {...sheet} trigger={<NewButton>Novo cartão</NewButton>} title="Novo cartão">
            {(close) => <CardForm book={book} headingRef={headingRef} onClose={close} />}
          </RecordSheet>
          {cards.length === 0 && (
            <EmptyState
              icon={CreditCard}
              title="Nenhum cartão"
              description="Cadastre um cartão para acompanhar faturas e limite."
            />
          )}
          {cards.length > 0 && (
            <Rows>
              {cards.map((card) => (
                <Row
                  key={card.id}
                  details={`Limite de R$ ${formatMoney(card.limit)} · ${cardDays(card.closing_day, card.due_day)}`}
                  name={
                    <RecordSheet {...sheet} trigger={<RowButton>{card.name}</RowButton>} title={card.name} noticeName="Cartão">
                      {(close) => (
                        <CardForm
                          book={book}
                          card={card}
                          used={ids_with_entries.includes(card.id)}
                          headingRef={headingRef}
                          onClose={close}
                        />
                      )}
                    </RecordSheet>
                  }
                />
              ))}
            </Rows>
          )}
        </div>
      )}
    </FinanceBlock>
  );
}

function CardForm({
  book,
  card,
  used = false,
  headingRef,
  onClose,
}: Props & { card?: Card; used?: boolean; onClose: () => void }) {
  const [opened] = useState(card);
  const form = useForm({
    resolver: zodResolver(cardSchema),
    defaultValues: {
      name: opened?.name ?? "",
      limit: opened ? formatMoney(opened.limit) : "",
      closing_day: String(opened?.closing_day ?? ""),
      due_day: String(opened?.due_day ?? ""),
      last_digits: opened?.last_digits ?? "",
    },
  });
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={({ last_digits, ...values }) =>
        saveCard(book.id, opened, { ...values, last_digits: last_digits || null })
      }
      done="Cartão salvo."
      removal={
        opened &&
        removalOf({
          name: opened.name,
          used,
          usedText: `Os lançamentos antigos continuam com ${opened.name}. Depois, não dá mais para ver as faturas dele nem corrigir valor ou data das compras já pagas.`,
          done: "Cartão excluído.",
          run: () => removeCard(book.id, opened.id),
        })
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome do cartão" help="Use um apelido, como Cartão Azul." />
      <FormField label="Limite em reais" error={form.formState.errors.limit?.message}>
        {(control) => <MoneyField {...control} {...form.register("limit")} />}
      </FormField>
      <div className="space-y-2">
        <div className="grid grid-cols-2 items-start gap-4 large-text:grid-cols-1">
          <TextField form={form} name="closing_day" label="Dia do fechamento" numeric />
          <TextField form={form} name="due_day" label="Dia do vencimento" numeric />
        </div>
        {opened && (
          <p className="text-sm text-muted-foreground">Vale para as próximas faturas. As já fechadas não mudam.</p>
        )}
      </div>
      <TextField
        form={form}
        name="last_digits"
        label="Últimos 4 dígitos (opcional)"
        help={lastDigitsHelp("o cartão")}
        numeric
      />
      <ExternalReference text={opened?.external_reference} />
    </RecordForm>
  );
}
