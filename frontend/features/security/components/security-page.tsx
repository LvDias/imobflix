"use client";

import Link from "next/link";
import { useIsMutating } from "@tanstack/react-query";
import { useLayoutEffect, useState } from "react";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { Card } from "@/components/ui/card";
import { useCurrentUser } from "@/lib/session";
import { securityFormKey } from "../api/use-security";
import { AccountExportCard } from "./account-export-card";
import { ContactCard } from "./contact-card";
import { MarketingCard } from "./marketing-card";
import { MorningEmailCard } from "./morning-email-card";
import { OwnDataCard } from "./own-data-card";
import { PasswordCard } from "./password-card";
import { SessionsCard } from "./sessions-card";
import { TwoFactorCard } from "./two-factor-card";

export type FormName = "email" | "phone" | "password" | "two-factor" | "own-data" | "account-export" | "account-export-download";

export type Forms = {
  open: FormName | null;
  locked: boolean;
  show: (name: FormName | null) => void;
  /** Why no other form opens now: what is open has a code or a key that would be lost. Ending a session never waits. */
  waitsFor: string | null;
  setWaitsFor: (reason: string | null) => void;
};

type Slots = {
  children?: React.ReactNode;
  /** "Leia lá", which opens the conversations of the chat for whoever can. */
  conversationsLink?: React.ReactNode;
};

export function SecurityPage({ children, conversationsLink = "Leia lá" }: Slots) {
  const [codes, setCodes] = useState<string[] | null>(null);
  const [visit, setVisit] = useState(0);
  useLayoutEffect(() => () => setVisit((current) => current + 1), []);

  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader title="Segurança" before={<SettingsBackLink />} />
      <Cards key={visit} codes={codes} onCodes={setCodes} conversationsLink={conversationsLink}>
        {children}
      </Cards>
    </div>
  );
}

function Cards({
  codes,
  onCodes,
  children,
  conversationsLink,
}: Slots & {
  codes: string[] | null;
  onCodes: (codes: string[] | null) => void;
}) {
  const [open, show] = useState<FormName | null>(null);
  const { data: user } = useCurrentUser();
  const [waitsFor, setWaitsFor] = useState<string | null>(null);
  const sending = useIsMutating({ mutationKey: securityFormKey }) > 0;
  const forms = { open, show, locked: sending || codes !== null, waitsFor, setWaitsFor };
  return (
    <>
      <ContactCard forms={forms} />
      <PasswordCard forms={forms} />
      <TwoFactorCard forms={forms} codes={codes} onCodes={onCodes} />
      <MarketingCard />
      {user?.morning_email_enabled && <MorningEmailCard />}
      <SessionsCard locked={forms.locked} />
      <Card className="gap-2 p-4">
        <h2 className="text-base font-semibold">Atividade de segurança</h2>
        <p className="text-sm text-muted-foreground">
          Entradas, trocas de senha e outras mudanças no seu acesso e nos seus dados.
        </p>
        <Link
          href="/configuracoes/seguranca/atividade"
          className="inline-flex min-h-11 items-center self-start text-sm text-primary underline md:min-h-0"
        >
          Ver atividade
        </Link>
      </Card>
      {children}
      <OwnDataCard forms={forms} conversationsLink={conversationsLink} />
      {user?.account_export_enabled && <AccountExportCard forms={forms} />}
    </>
  );
}
