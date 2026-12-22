"use client";

import { useState } from "react";
import { LogOut } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { replaceDocument } from "@/lib/session";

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
    } catch {
      toast.error("Não foi possível sair. Tente de novo.");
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
