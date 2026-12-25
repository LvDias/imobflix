"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { useMyDepartures, type MyDeparture } from "../api/use-record";
import { CreateAccount, customersOf, DocumentsTerm, progressText, propertiesOf, useOwnAccount, waitingText } from "./my-arrivals";

// First of the page, while customers of who left an agency are on the way.
export function MyArrivalsBlock() {
  const { own } = useOwnAccount();
  const query = useMyDepartures(1, Boolean(useCurrentUser().data?.departures_enabled));
  const waiting = query.data?.data.filter((departure) => {
    const { arrived, total } = propertiesOf(departure);
    // With the account, a property may wait for months, for a hold or a rental: it is only in the page of the departure.
    return departure.customers_waiting > 0 || (!own && total > arrived);
  });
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
            <Link href={`/configuracoes/seguranca/saidas/${departure.id}`}>Ver saída</Link>
          </Button>
        ) : (
          <CreateAccount />
        )
      }
    >
      {hasAccount ? (
        <p className="text-sm">{progressText(customersOf(departure))}</p>
      ) : (
        <>
          <p className="text-sm">{waitingText(departure)} Crie a sua conta individual, que é grátis, para receber.</p>
          <DocumentsTerm departure={departure} />
        </>
      )}
    </HomeBlock>
  );
}
