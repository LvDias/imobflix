"use client";

import { useSwitchAccount } from "@/components/shared/account-list";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";

// In the page of the new terms, for who does not want to accept them. The departure is always of the active account, and
// the person may have another one, or none chosen: opening it changes the account first.
export function LeaveBeforeTerms() {
  const { data: user } = useCurrentUser();
  const { failure, open, pendingId } = useSwitchAccount();
  const agencies = user?.pending_terms?.agencies_to_leave ?? [];
  if (agencies.length === 0) return null;
  return (
    <div className="space-y-3">
      <p className="text-sm">
        Você também pode sair da imobiliária sem aceitar. Antes de confirmar, você vê o que vai com você e o que fica.
      </p>
      {failure && (
        <div key={failure.text} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure.text}</FormAlert>
        </div>
      )}
      {agencies.map(({ id, name }) => (
        <Button
          key={id}
          variant="outline"
          className="h-auto min-h-11 w-full whitespace-normal wrap-anywhere aria-disabled:opacity-50 md:w-fit"
          aria-disabled={pendingId !== undefined}
          onClick={() => void open({ id }, "/novos-termos/sair")}
        >
          Ver a saída de {name}
        </Button>
      ))}
    </div>
  );
}
