"use client";

import { useEffect, useId, useState } from "react";
import { CircleAlert, Download } from "lucide-react";
import { focusOnMount } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { brandName } from "@/lib/brand";
import { showsRecoveryCodes } from "@/components/shared/shows-recovery-codes";
import { CopyButton } from "@/components/shared/copy-button";
import { buttonClass } from "./inline-form";

function useUnloadWarning() {
  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    const leaveByDocument = (event: MouseEvent) => {
      const link = event.target instanceof Element ? event.target.closest("a") : null;
      if (!link || link.target || link.origin !== window.location.origin) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      event.stopPropagation();
      window.location.assign(link.href);
    };
    window.addEventListener("beforeunload", warn);
    window.addEventListener("click", leaveByDocument, true);
    document.documentElement.setAttribute(showsRecoveryCodes, "");
    return () => {
      document.documentElement.removeAttribute(showsRecoveryCodes);
      window.removeEventListener("beforeunload", warn);
      window.removeEventListener("click", leaveByDocument, true);
    };
  }, []);
}

function download(text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = `${brandName.toLowerCase()}-codigos-de-recuperacao.txt`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export function RecoveryCodes({ codes, onDone }: { codes: string[]; onDone: () => void }) {
  const id = useId();
  const [saved, setSaved] = useState(false);
  const [refused, setRefused] = useState(false);
  const text = codes.join("\n");
  useUnloadWarning();

  return (
    <form
      noValidate
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (saved) return onDone();
        setRefused(true);
        document.getElementById(id)?.focus();
      }}
    >
      <h3 ref={focusOnMount} tabIndex={-1} className="font-semibold">
        Etapa 4 de 4: guarde os códigos de recuperação
      </h3>
      <p className="text-sm">
        Se você perder o celular, use um destes códigos para entrar. Cada um funciona uma vez.{" "}
        <strong className="font-semibold">Eles não serão mostrados de novo.</strong>
      </p>
      <ol className="grid list-inside list-decimal gap-2 rounded-md border p-4 font-mono md:grid-cols-2">
        {codes.map((code) => (
          <li key={code}>{code}</li>
        ))}
      </ol>
      <div className="flex flex-col gap-2 md:flex-row md:items-center">
        <CopyButton text={text}>Copiar códigos</CopyButton>
        <Button type="button" variant="outline" className={buttonClass} onClick={() => download(text)}>
          <Download aria-hidden />
          Baixar
        </Button>
      </div>
      <div className="space-y-1">
        <label htmlFor={id} className="flex min-h-11 items-center gap-3 text-sm">
          <Checkbox
            id={id}
            checked={saved}
            aria-invalid={refused && !saved}
            aria-describedby={refused && !saved ? `${id}-error` : undefined}
            onCheckedChange={(checked) => setSaved(checked === true)}
          />
          Guardei os códigos em um lugar seguro.
        </label>
        {refused && !saved && (
          <p id={`${id}-error`} className="flex items-start gap-1.5 text-sm text-destructive">
            <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            Confirme que você guardou os códigos.
          </p>
        )}
      </div>
      <Button type="submit" className={buttonClass}>
        Concluir
      </Button>
    </form>
  );
}
