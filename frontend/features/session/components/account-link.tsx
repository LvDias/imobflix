"use client";

import { useEffect, useState } from "react";
import { toast } from "sonner";
import { accountSummary } from "@/components/shared/account-kind";
import { useSwitchAccount, type Account } from "@/components/shared/account-list";
import { FormAlert } from "@/components/shared/form-alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";

const chargesPath = "/financeiro/avisos";

// Null without a link; empty, so never an account, when it is repeated.
function linkedAccount() {
  if (window.location.pathname !== chargesPath) return null;
  const [linked = null, ...others] = new URLSearchParams(window.location.search).getAll("conta");
  return others.length > 0 ? "" : linked;
}

function pathWithoutAccount() {
  const params = new URLSearchParams(window.location.search);
  params.delete("conta");
  return params.size > 0 ? `${chargesPath}?${params}` : chargesPath;
}

export function pathAfterChoosing(accountId: string) {
  const linked = linkedAccount();
  if (linked === null) return "/";
  return linked === accountId ? pathWithoutAccount() : chargesPath + window.location.search;
}

const forgetLink = () => window.history.replaceState(null, "", pathWithoutAccount());

// The address is untrusted: it is only compared with the person's own accounts, and never switches by itself.
export function AccountLink({ accounts, activeId }: { accounts: Account[]; activeId: string }) {
  const [linked] = useState(linkedAccount);
  // Kept when the switch finds out that it was lost, so the question stays with the reason.
  const [account] = useState(() => accounts.find(({ id }) => id === linked));
  const [asking, setAsking] = useState(account !== undefined && linked !== activeId);
  const unknown = linked !== null && !account;
  const resolved = linked !== null && !asking;

  useEffect(() => {
    if (unknown) toast.error("Não foi possível abrir este link.", { id: "conta" });
  }, [unknown]);
  useEffect(() => {
    if (resolved && linkedAccount() !== null) forgetLink();
  }, [resolved]);

  if (!account) return null;
  return (
    <AccountQuestion
      open={asking}
      account={account}
      current={accounts.find(({ id }) => id === activeId)}
      onStay={() => setAsking(false)}
    />
  );
}

function AccountQuestion({
  open,
  account,
  current,
  onStay,
}: {
  open: boolean;
  account: Account;
  current: Account | undefined;
  onStay: () => void;
}) {
  const switching = useSwitchAccount();
  const pending = switching.pendingId !== undefined;
  return (
    <AlertDialog open={open} onOpenChange={(next) => !next && !pending && onStay()}>
      <AlertDialogContent
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          document.getElementById("conteudo")?.focus();
        }}
      >
        <AlertDialogHeader>
          <AlertDialogTitle className="wrap-anywhere">Abrir a conta {account.name}?</AlertDialogTitle>
          <AlertDialogDescription className="wrap-anywhere">
            Este link é dessa conta ({accountSummary(account)}).
            {current && ` Você está em ${current.name} (${accountSummary(current)}).`}
          </AlertDialogDescription>
        </AlertDialogHeader>
        {switching.failure && <FormAlert>{switching.failure.text}</FormAlert>}
        <AlertDialogFooter>
          <AlertDialogCancel className="h-11 md:h-9">Ficar na conta atual</AlertDialogCancel>
          <Button
            className="h-11 aria-disabled:opacity-50 md:h-9"
            aria-disabled={pending}
            onClick={() => void switching.open(account, pathWithoutAccount())}
          >
            {pending ? "Trocando…" : "Abrir a conta"}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
