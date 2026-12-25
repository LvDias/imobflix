"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCurrentUser } from "@/lib/session";
import { useMyDepartures, type MyDeparture } from "../api/use-record";
import { CreateAccount, customersOf, DocumentsTerm, progressText, propertiesOf, useOwnAccount, waitingText } from "./my-arrivals";

const departurePath = ({ id }: MyDeparture) => `/configuracoes/seguranca/saidas/${id}`;
const useMine = () => useMyDepartures(1, Boolean(useCurrentUser().data?.departures_enabled));

const onTheWay = ({ arrived, total }: { arrived: number; total: number }) =>
  total === 1 ? "Seu cliente está chegando." : `Seus clientes estão chegando: ${arrived} de ${total}.`;

// Before everything: without an answer, the data is erased. The API says neither who asked nor how many have the term.
export function RequestTermsBlock() {
  const query = useMine();
  return query.data?.data.map((departure) =>
    departure.requests_until ? (
      <OfRequests key={departure.id} departure={departure} until={departure.requests_until} query={query} />
    ) : null,
  );
}

function OfRequests({ departure, until, query }: { departure: MyDeparture; until: string; query: ReturnType<typeof useMyDepartures> }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <HomeBlock
      title={`Pedido de um cliente de ${departure.agency_name ?? "uma imobiliária"}`}
      count={1}
      showsCount={false}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href={departurePath(departure)}>Ver pedido</Link>
        </Button>
      }
    >
      <p className="text-sm">
        Um cliente pediu para apagar dados.{" "}
        <strong className="font-semibold">
          Responda até o fim do dia {formatDay(until)}. Sem resposta, os dados são apagados.
        </strong>
      </p>
    </HomeBlock>
  );
}

// In the page that creates an account, for who left an agency and may not know what it is for.
export function WaitingForAccount() {
  const waiting = useMine().data?.data.filter(isWaiting) ?? [];
  if (waiting.length === 0) return null;
  return (
    <div className="space-y-1 rounded-md border p-4 text-sm">
      <p>
        <strong className="font-semibold">{waitingText(...waiting)}</strong> Crie a conta individual para receber.
      </p>
      <Link
        href={waiting.length === 1 ? departurePath(waiting[0]) : "/configuracoes/seguranca/saidas"}
        className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
      >
        {waiting.length === 1 ? "Ver sua saída" : "Ver suas saídas"}
      </Link>
    </div>
  );
}

function isWaiting(departure: MyDeparture) {
  const { arrived, total } = propertiesOf(departure);
  return departure.customers_waiting > 0 || total > arrived;
}

// First of the page, while customers of who left an agency are on the way.
export function MyArrivalsBlock() {
  const { own } = useOwnAccount();
  const query = useMine();
  const waiting = query.data?.data.filter((departure) =>
    // With the account, a property may wait for months, for a hold or a rental: it is only in the page of the departure.
    own ? departure.customers_waiting > 0 : isWaiting(departure),
  );
  return waiting?.map((departure) => <OfDeparture key={departure.id} departure={departure} query={query} hasAccount={Boolean(own)} />);
}

function OfDeparture({
  departure,
  query,
  hasAccount,
}: {
  departure: MyDeparture;
  query: ReturnType<typeof useMyDepartures>;
  hasAccount: boolean;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const what = departure.customers_waiting > 0 ? "Clientes" : "Imóveis";
  return (
    <HomeBlock
      title={`${what} de ${departure.agency_name ?? "uma imobiliária"}`}
      count={1}
      showsCount={false}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        hasAccount ? (
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={departurePath(departure)}>Ver saída</Link>
          </Button>
        ) : (
          <CreateAccount />
        )
      }
    >
      {hasAccount ? (
        <p className="text-sm">
          {departure.is_delivery_paused
            ? `${progressText(customersOf(departure))} Você já pode usar a conta.`
            : `${onTheWay(customersOf(departure))} Isso pode levar algumas horas. Você não precisa fazer nada e já pode usar a conta.`}
        </p>
      ) : (
        <>
          <p className="text-sm">{waitingText(departure)} Crie a sua conta individual, que é grátis, para receber.</p>
          <DocumentsTerm departure={departure} />
        </>
      )}
    </HomeBlock>
  );
}
