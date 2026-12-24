"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { createContext, useContext, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Sparkles } from "lucide-react";
import { toast } from "sonner";
import { moreItemClass, sidebarItemClass } from "@/components/shared/app-shell";
import { EmptyState } from "@/components/shared/empty-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { SaveFailure } from "@/components/shared/save-failure";
import { SettingsRow } from "@/components/shared/settings-list";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Sheet, SheetClose, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { assistantKey, useAcceptAssistantText, useAssistant, type Assistant } from "../api/use-assistant";
import { assistantTextVersion } from "../text-version";
import { PersonText, TextToReload } from "./acceptance-text";

const settingsPath = "/configuracoes/ajuda-com-ia";
const name = "Ajuda com IA";

type Opener = { openFrom: (button: HTMLElement) => void; barRef: React.RefObject<HTMLButtonElement | null> };
const OpenerContext = createContext<Opener | null>(null);

export function AssistantProvider({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const client = useQueryClient();
  const { data: assistant } = useAssistant();
  const [open, setOpen] = useState(false);
  const [lastPathname, setLastPathname] = useState(pathname);
  const opener = useRef<HTMLElement>(null);
  const barRef = useRef<HTMLButtonElement>(null);
  if (pathname !== lastPathname) {
    setLastPathname(pathname);
    setOpen(false);
  }
  const isOn = assistant?.status === "on";
  if (open && !isOn) setOpen(false);
  const openFrom = (button: HTMLElement) => {
    opener.current = button;
    setOpen(true);
  };
  return (
    <OpenerContext value={{ openFrom, barRef }}>
      {children}
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent
          className="w-full gap-0 pb-[env(safe-area-inset-bottom)] sm:max-w-none md:max-w-[30rem]"
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            // Read now: when the chat stops, this sheet leaves with what it last drew.
            const now = client.getQueryData<Assistant | null>(assistantKey);
            if (now && now.status !== "on") toast.warning(stoppedText(now));
            // A link of the sheet opened another page, which already has the focus.
            if (document.activeElement !== document.body) return;
            // The row of "Mais" is gone with its sheet: the button of the top bar does the same.
            (opener.current?.isConnected ? opener.current : (barRef.current ?? document.querySelector("h1")))?.focus();
          }}
        >
          <SheetHeader className="pr-14">
            <SheetTitle>{name}</SheetTitle>
            <SheetDescription>Usa o Claude, da Anthropic.</SheetDescription>
          </SheetHeader>
          <div className="min-h-0 flex-1 overflow-y-auto px-4 pt-1 pb-6">
            {assistant?.accepted ? (
              <div ref={focusOnMount} tabIndex={-1}>
                <EmptyState
                  icon={Sparkles}
                  title="Disponível em breve"
                  description="Esta área ainda está em construção. Ela aparecerá aqui assim que estiver pronta."
                />
              </div>
            ) : (
              <FirstUse
                outdated={assistant?.text_version !== assistantTextVersion}
                onSamePage={() => {
                  if (pathname === settingsPath) setOpen(false);
                }}
              />
            )}
          </div>
        </SheetContent>
      </Sheet>
    </OpenerContext>
  );
}

function stoppedText({ status, can_manage }: Assistant) {
  if (status === "off") return "A Ajuda com IA está desligada nesta conta.";
  return `A Ajuda com IA está parada até ${can_manage ? "você" : "o titular"} aceitar o texto novo.`;
}

function FirstUse({ outdated, onSamePage }: { outdated: boolean; onSamePage: () => void }) {
  const accept = useAcceptAssistantText();
  if (outdated) {
    return (
      <div ref={focusOnMount} tabIndex={-1}>
        <FormAlert>
          <TextToReload />
        </FormAlert>
      </div>
    );
  }
  return (
    <form
      method="post"
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (!accept.isPending) accept.mutate();
      }}
    >
      <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
        Antes de começar
      </h3>
      <PersonText />
      <Link
        href={settingsPath}
        onClick={onSamePage}
        className="inline-flex h-11 items-center rounded-md text-sm text-primary underline md:h-auto"
      >
        Ler o texto completo
      </Link>
      {accept.error && <SaveFailure key={accept.submittedAt} error={accept.error} />}
      <div className="grid grid-cols-2 gap-2">
        <SubmitButton pending={accept.isPending} pendingLabel="Continuando…">
          Continuar
        </SubmitButton>
        <SheetClose asChild>
          <Button type="button" variant="outline" className="h-11 w-full">
            Agora não
          </Button>
        </SheetClose>
      </div>
    </form>
  );
}

const places = {
  sidebar: sidebarItemClass,
  bar: "-mr-2 flex size-11 shrink-0 items-center justify-center rounded-md hover:bg-accent",
  more: `w-full ${moreItemClass}`,
};

export function AssistantEntry({ place }: { place: keyof typeof places }) {
  const { data: assistant } = useAssistant();
  const opener = useContext(OpenerContext);
  const isOn = assistant?.status === "on";
  if (!assistant || !opener || (!isOn && !assistant.can_manage)) return null;

  const content = (
    <>
      <Sparkles className="size-5" aria-hidden />
      <span className={place === "bar" ? "sr-only" : undefined}>{name}</span>
    </>
  );
  const entry = isOn ? (
    <button
      type="button"
      ref={place === "bar" ? opener.barRef : undefined}
      aria-haspopup="dialog"
      className={places[place]}
      onClick={(event) => opener.openFrom(event.currentTarget)}
    >
      {content}
    </button>
  ) : (
    <Link href={settingsPath} className={places[place]}>
      {content}
    </Link>
  );
  if (place === "bar") return entry;
  if (place === "more") {
    return (
      <li>
        <SheetClose asChild>{entry}</SheetClose>
      </li>
    );
  }
  return (
    <li data-help className="mt-auto">
      {entry}
    </li>
  );
}

export function AssistantSettingsRow() {
  const { data: assistant } = useAssistant();
  if (!assistant || (assistant.status !== "on" && !assistant.can_manage)) return null;
  return (
    <SettingsRow
      label={name}
      href={settingsPath}
      icon={Sparkles}
      description={assistant.can_manage ? "Ligue ou desligue." : "Veja o que é enviado e o que fica guardado."}
    />
  );
}
