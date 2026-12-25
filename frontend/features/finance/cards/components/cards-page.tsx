"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { CircleAlert, CreditCard } from "lucide-react";
import { parseAsString, useQueryStates } from "nuqs";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { isValidDate } from "@/components/shared/business-date";
import { EmptyState } from "@/components/shared/empty-state";
import { focusNext } from "@/components/shared/focus-next";
import { Meter } from "@/components/shared/meter";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { invoiceName } from "../../shared/invoice-texts";
import { capitalize, shownDate } from "../../shared/periods";
import { useCardUsage, type CardUsage } from "../api/invoices";
import { InvoiceAmount, InvoiceBadge } from "./invoice-amount";
import { InvoiceView } from "./invoice-view";
import { cardDays } from "./texts";

const cardsPath = "/financeiro/cartoes";
const settingsPath = "/financeiro/ajustes";

export function CardsPage() {
  const { href } = useFinanceAddress();
  return (
    <FinancePage
      title="Cartões"
      actions={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href={href(settingsPath, { secao: "cartoes" })}>Gerenciar cartões</Link>
        </Button>
      }
      skeleton={<CardsSkeleton />}
    >
      {({ book }) => <CardsContent book={book} />}
    </FinancePage>
  );
}

function CardsContent({ book }: { book: Book }) {
  const { cartao, fatura } = useOwnAddress(useQueryStates({ cartao: parseAsString, fatura: parseAsString })[0]);
  const place = `${cartao} ${fatura}`;
  const [firstPlace, setFirstPlace] = useState<string | null>(place);
  const moved = firstPlace === null;
  if (!moved && firstPlace !== place) setFirstPlace(null);

  return (
    <FinanceBlock
      query={useCardUsage(book.id)}
      errorText="Não foi possível carregar os cartões."
      skeleton={<CardsSkeleton />}
    >
      {(cards) => {
        if (!cartao) return <CardList cards={cards} moved={moved} />;
        const card = cards.find(({ id }) => id === cartao);
        if (!card) return <CardNotFound />;
        const closingOn = fatura && isValidDate(fatura) ? fatura : card.invoice.closing_on;
        return (
          <InvoiceView
            key={card.id}
            book={book}
            card={card}
            closingOn={closingOn}
            inAddress={fatura === closingOn}
            moved={moved}
          />
        );
      }}
    </FinanceBlock>
  );
}

function CardsSkeleton() {
  return (
    <div className="grid gap-4 md:grid-cols-2">
      <Skeleton className="h-72 w-full" />
      <Skeleton className="h-72 w-full" />
    </div>
  );
}

function CardNotFound() {
  const { href } = useFinanceAddress();
  return (
    <EmptyState
      icon={CreditCard}
      title="Cartão não encontrado"
      description="Ele pode ter sido excluído deste livro."
      action={
        <Button asChild className="h-11 md:h-9">
          <Link href={href(cardsPath)}>Ver todos os cartões</Link>
        </Button>
      }
    />
  );
}

function CardList({ cards, moved }: { cards: CardUsage[]; moved: boolean }) {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (moved) focusNext(ref.current, document.querySelector("h1"));
  }, [moved]);

  return (
    <div ref={ref}>
      <Cards cards={cards} />
    </div>
  );
}

function Cards({ cards }: { cards: CardUsage[] }) {
  const { href } = useFinanceAddress();
  if (cards.length === 0) {
    return (
      <EmptyState
        icon={CreditCard}
        title="Nenhum cartão neste livro"
        description="Cadastre um cartão para acompanhar o limite e as faturas."
        action={
          <Button asChild className="h-11 md:h-9">
            <Link href={href(settingsPath, { secao: "cartoes" })}>Cadastrar cartão</Link>
          </Button>
        }
      />
    );
  }
  return (
    <div className="space-y-4">
      <p className="text-sm text-muted-foreground">
        O usado soma tudo o que ainda não foi pago, inclusive parcelas futuras.
      </p>
      <ul className="grid gap-4 md:grid-cols-2">
        {cards.map((card) => (
          <li key={card.id}>
            <CardSummary card={card} />
          </li>
        ))}
      </ul>
    </div>
  );
}

function CardSummary({ card }: { card: CardUsage }) {
  const { href } = useFinanceAddress();
  const { invoice } = card;
  const exceeded = card.available < 0;
  return (
    <Card className="h-full gap-4 p-4">
      <div>
        <h2 className="text-base font-semibold wrap-anywhere">{card.name}</h2>
        <p className="text-sm text-muted-foreground">{cardDays(card.closing_day, card.due_day)}</p>
      </div>
      <div className="space-y-2 text-sm">
        <p>
          Usado <Money cents={card.used} /> de <Money cents={card.limit} />
        </p>
        <Meter value={card.used} max={card.limit} tone={exceeded ? "destructive" : "primary"} />
        {exceeded && (
          <p className="flex items-center gap-1.5 font-semibold">
            <CircleAlert className="size-4 text-destructive" aria-hidden />
            Limite ultrapassado
          </p>
        )}
        <p>
          Disponível <Money cents={card.available} />
        </p>
      </div>
      <div className="mt-auto space-y-3 border-t pt-4">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <h3 className="text-sm font-semibold">{capitalize(invoiceName(invoice))}</h3>
          <InvoiceBadge invoice={invoice} />
        </div>
        <InvoiceAmount invoice={invoice} />
        <p className="text-sm text-muted-foreground tabular-nums">Vence em {shownDate(invoice.due_on)}</p>
        <Button asChild variant="outline" className="h-11 w-full md:h-9 md:w-auto">
          <Link
            href={href(cardsPath, { cartao: card.id, fatura: invoice.closing_on })}
            aria-label={`Ver faturas de ${card.name}`}
          >
            Ver faturas
          </Link>
        </Button>
      </div>
    </Card>
  );
}
