"use client";

import { useState } from "react";
import { LogOut } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { replaceDocument } from "@/lib/session";
import { saidDoubt } from "./lasting-notice";

// The computer may belong to somebody else: the notice stays, and says what to do from another device.
const nextToSignOut =
  "toque de novo em Sair. Até lá, a conta pode continuar aberta neste aparelho. Se ele não é seu e isso não funcionar, entre no Imobflix pelo seu celular e, em Segurança, encerre a sessão dele";

export function SignOut({ name, onSignOut }: { name: string; onSignOut: () => Promise<void> }) {
  return (
    <div className="flex flex-col gap-3 border-t pt-6 md:flex-row md:items-center md:justify-between">
      <p className="font-semibold break-words">{name}</p>
      <SignOutButton onSignOut={onSignOut} />
    </div>
  );
}

export function SignOutButton({
  onSignOut,
  leaveTo = "/entrar",
}: {
  onSignOut: () => Promise<void>;
  leaveTo?: string;
}) {
  const [leaving, setLeaving] = useState(false);

  async function signOut() {
    if (leaving) return;
    setLeaving(true);
    try {
      await onSignOut();
      replaceDocument(leaveTo);
    } catch (error) {
      if (!saidDoubt(error, "sign-out", "você saiu", nextToSignOut)) toast.error("Não foi possível sair. Tente de novo.");
      setLeaving(false);
    }
  }

  return (
    <Button variant="outline" className="h-11 w-full md:w-auto" aria-disabled={leaving} onClick={signOut}>
      <LogOut aria-hidden />
      {leaving ? "Saindo…" : "Sair"}
    </Button>
  );
}
