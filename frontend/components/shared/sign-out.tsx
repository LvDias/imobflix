"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";
import { LogOut } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";

export function SignOut({ name, onSignOut }: { name: string; onSignOut: () => Promise<void> }) {
  const router = useRouter();
  const [leaving, setLeaving] = useState(false);

  async function signOut() {
    if (leaving) return;
    setLeaving(true);
    try {
      await onSignOut();
      router.replace("/entrar");
    } catch {
      toast.error("Não foi possível sair. Tente de novo.");
      setLeaving(false);
    }
  }

  return (
    <div className="flex flex-col gap-3 border-t pt-6 md:flex-row md:items-center md:justify-between">
      <p className="font-semibold break-words">{name}</p>
      <Button variant="outline" className="h-11 w-full md:w-auto" aria-disabled={leaving} onClick={signOut}>
        <LogOut aria-hidden />
        {leaving ? "Saindo…" : "Sair"}
      </Button>
    </div>
  );
}
