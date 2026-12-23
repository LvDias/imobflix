"use client";

import { useState } from "react";
import { Copy } from "lucide-react";
import { Button } from "@/components/ui/button";

export function CopyButton({ text, children }: { text: string; children: string }) {
  const [result, setResult] = useState<"copied" | "failed">();

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setResult("copied");
    } catch {
      setResult("failed");
    }
  }

  return (
    <>
      <Button type="button" variant="outline" className="h-11 w-full md:h-9 md:w-auto" onClick={copy}>
        <Copy aria-hidden />
        {result === "copied" ? "Copiado" : children}
      </Button>
      <span role="status" className={result === "failed" ? "text-sm" : "sr-only"}>
        {result === "copied" && "Copiado"}
        {result === "failed" && "Não foi possível copiar. Selecione o texto e copie."}
      </span>
    </>
  );
}
