"use client";

import Link from "next/link";
import { useMemberDepartures } from "../api/use-record";
import { searchHash } from "./departed-customer-search";
import { useSeesDepartures } from "./member-departures-page";

// Only when somebody left. A failed read shows nothing: the way in is not worth a warning in Membros.
export function MemberDeparturesLink() {
  const { data } = useMemberDepartures(1, useSeesDepartures());
  if (!data?.meta.total) return null;
  return (
    <Link
      href="/configuracoes/membros/saidas"
      className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0"
    >
      Quem saiu
    </Link>
  );
}

export function WhoLeftHint() {
  const { data } = useMemberDepartures(1, useSeesDepartures());
  if (!data?.meta.total) return null;
  return (
    <p className="text-center text-sm">
      Se ele saiu com um corretor, procure em{" "}
      <Link href={`/configuracoes/membros/saidas${searchHash}`} className="text-primary underline">
        Quem saiu
      </Link>
      .
    </p>
  );
}
