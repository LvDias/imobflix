"use client";

import { useId } from "react";
import { accountSummary } from "@/components/shared/account-kind";
import { useSwitchAccount, type Account } from "@/components/shared/account-list";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { replaceDocument } from "@/lib/session";

// Creating an account or joining one never changes the active one by itself.
export function AccountReady({
  title,
  description,
  label,
  account,
  current,
}: {
  title: string;
  description: string;
  label: string;
  account: Account;
  current: Account | undefined;
}) {
  const id = useId();
  const switching = useSwitchAccount();
  const busy = switching.pendingId !== undefined;
  const rows = [{ key: "new", label, account }, ...(current ? [{ key: "current", label: "Conta atual", account: current }] : [])];
  return (
    <div className="space-y-6">
      <PageHeader
        title={title}
        description={current ? `${description} Você continua na conta atual até trocar.` : description}
      />
      <dl className="space-y-4 text-sm">
        {rows.map((row) => (
          <div key={row.key}>
            <dt className="text-muted-foreground">{row.label}</dt>
            <dd id={`${id}-${row.key}`} className="wrap-anywhere">
              <span className="block text-base font-semibold">{row.account.name}</span> {accountSummary(row.account)}
            </dd>
          </div>
        ))}
      </dl>
      {switching.failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{switching.failure.text}</FormAlert>
        </div>
      )}
      <div className="space-y-3">
        <Button
          className="h-11 w-full"
          aria-describedby={`${id}-new`}
          aria-disabled={busy}
          onClick={() => void switching.open(account)}
        >
          {busy ? "Trocando…" : "Abrir a conta"}
        </Button>
        {current && (
          <Button
            variant="outline"
            className="h-11 w-full"
            aria-describedby={`${id}-current`}
            aria-disabled={busy}
            onClick={() => !busy && replaceDocument("/")}
          >
            Ficar na conta atual
          </Button>
        )}
      </div>
    </div>
  );
}
