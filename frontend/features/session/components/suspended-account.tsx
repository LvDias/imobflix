import Link from "next/link";
import { newAccounts } from "@/components/shared/account-kind";
import { AccountList, useSwitchAccount, type Account } from "@/components/shared/account-list";
import { PageHeader } from "@/components/shared/page-header";
import { SecurityLink } from "@/components/shared/security-link";
import { SignOutButton } from "@/components/shared/sign-out";
import { SupportText } from "@/components/shared/support-contact";
import { Button } from "@/components/ui/button";
import { signOut } from "@/lib/session";
import { pathAfterChoosing } from "./account-link";

// The sentence of the API, which refuses every route of the account. No reason, no day and no promise about the data.
const suspendedText = "Esta conta está suspensa. Fale com o suporte.";

export function SuspendedAccount({
  account,
  accounts,
  createsIndividual,
}: {
  account: Account;
  accounts: Account[];
  createsIndividual: boolean;
}) {
  const switching = useSwitchAccount();
  const others = accounts.filter(({ is_suspended }) => !is_suspended);
  return (
    <div className="mx-auto max-w-md space-y-6">
      <PageHeader title="Conta suspensa" details={<p className="font-medium wrap-anywhere">{account.name}</p>} />
      <p>
        <SupportText text={suspendedText} />
      </p>
      {others.length > 0 && (
        <section aria-labelledby="outra-conta" className="space-y-3">
          <h2 id="outra-conta" className="text-base font-semibold">
            Abrir outra conta
          </h2>
          <AccountList accounts={others} switching={switching} onPick={({ id }) => void switching.open({ id }, pathAfterChoosing(id))} />
        </section>
      )}
      {createsIndividual && (
        <Button asChild variant="outline" className="h-auto min-h-11 w-full whitespace-normal">
          <Link href={newAccounts.individual.path}>{newAccounts.individual.label}</Link>
        </Button>
      )}
      <div className="flex flex-col gap-3 border-t pt-6 md:flex-row md:items-center md:justify-between">
        <SecurityLink />
        <SignOutButton onSignOut={signOut} />
      </div>
    </div>
  );
}
