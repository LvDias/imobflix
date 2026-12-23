"use client";

import { useState } from "react";
import { AccountList, useSwitchAccount, type Account } from "@/components/shared/account-list";
import { PageHeader } from "@/components/shared/page-header";
import { SignOutButton } from "@/components/shared/sign-out";
import { signOut, takeLostAccount } from "@/lib/session";
import { pathAfterChoosing } from "./account-link";

export function AccountChoice({ personId, accounts }: { personId: string; accounts: Account[] }) {
  const switching = useSwitchAccount();
  const [lost] = useState(() => takeLostAccount(personId));
  return (
    <div className="mx-auto max-w-md space-y-6">
      <PageHeader
        title={lost ? "Escolha outra conta" : "Escolha uma conta"}
        description={lost ? `Você não tem mais acesso à conta ${lost}.` : "Escolha qual conta você quer abrir agora."}
      />
      <AccountList accounts={accounts} switching={switching} onPick={(account) => void switching.open(account, pathAfterChoosing(account.id))} />
      <div className="border-t pt-6">
        <SignOutButton onSignOut={signOut} />
      </div>
    </div>
  );
}
