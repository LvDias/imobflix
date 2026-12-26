"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { createContext, useContext, useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { History, Sparkles, SquarePen } from "lucide-react";
import { toast } from "sonner";
import { moreItemClass, sidebarItemClass } from "@/components/shared/app-shell";
import { focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { SaveFailure } from "@/components/shared/save-failure";
import { SettingsRow } from "@/components/shared/settings-list";
import { shownTitle } from "@/components/shared/shown-element";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Sheet, SheetClose, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { useVisibleArea } from "@/lib/use-visible-area";
import {
  assistantKey,
  choosesPersonalBooks,
  useAcceptAssistantText,
  useAssistant,
  type Assistant,
} from "../api/use-assistant";
import { settingsPath } from "../settings-path";
import { assistantTextVersion } from "../text-version";
import { useChat } from "../use-chat";
import { PersonText, TextToReload } from "./acceptance-text";
import { ChatView } from "./chat";
import { BackButton, ConversationList, ConversationView } from "./conversations";

const name = "Ajuda com IA";

type Opener = {
  openFrom: (button: HTMLElement, at?: "conversations") => void;
  barRef: React.RefObject<HTMLButtonElement | null>;
};
export const OpenerContext = createContext<Opener | null>(null);

export function AssistantProvider({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const client = useQueryClient();
  const { data: assistant } = useAssistant();
  const [open, setOpen] = useState(false);
  const chat = useChat();
  const { height, isLow, style } = useVisibleArea();
  // "" is the list of conversations, and null the chat.
  const [conversation, setConversation] = useState<string | null>(null);
  const [stopped, setStopped] = useState("");
  const [lastPathname, setLastPathname] = useState(pathname);
  const opener = useRef<HTMLElement>(null);
  const barRef = useRef<HTMLButtonElement>(null);
  const closedRef = useRef(false);
  const hasEntry = showsEntry(assistant);
  const hasConversations = Boolean(assistant?.has_conversations);
  useEffect(() => {
    // Whoever erased their last conversation loses the entry, or the link to them, right after the sheet gave the focus back to it.
    const isGone = !hasEntry || !hasConversations;
    if (isGone && closedRef.current && document.activeElement === document.body) shownTitle()?.focus();
  }, [hasEntry, hasConversations]);
  if (pathname !== lastPathname) {
    setLastPathname(pathname);
    setOpen(false);
  }
  const isOn = assistant?.status === "on";
  const canAsk = isOn && assistant.accepted;
  const hasChat = chat.turns.length > 0 || chat.conversationId !== null || chat.draft !== "";
  const { forget, isAnswering } = chat;
  useEffect(() => {
    if (!open && !isAnswering) forget();
  }, [forget, isAnswering, open]);
  // Who has conversations, or is reading them, stays: the list says that the chat stopped.
  const nothingLeft = assistant && !isOn && conversation === null && !assistant.has_conversations && !hasChat;
  if (open && (assistant === null || nothingLeft)) {
    setOpen(false);
    setStopped(assistant ? stoppedText(assistant) : "");
  }
  useEffect(() => {
    if (stopped) toast.warning(stopped);
  }, [stopped]);
  // Each person reads and erases their own also while it is stopped, or before going on in the text: only asking needs it.
  const shown = isOn || hasChat ? conversation : (conversation ?? "");
  const showChat = () => setConversation(null);
  const startNew = () => {
    chat.open(null);
    showChat();
  };
  const openConversation = (id: string) => {
    if (!canAsk) return setConversation(id);
    chat.open(id);
    showChat();
  };
  const onSamePage = () => {
    if (pathname === settingsPath) setOpen(false);
  };
  const openFrom: Opener["openFrom"] = (button, at) => {
    opener.current = button;
    setStopped("");
    setConversation(isOn && !at ? null : "");
    setOpen(true);
  };
  return (
    <OpenerContext value={{ openFrom, barRef }}>
      {children}
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent
          data-low={isLow || undefined}
          style={style}
          className="group/chat w-full gap-0 pb-[env(safe-area-inset-bottom)] sm:max-w-none md:max-w-[30rem]"
          onInteractOutside={(event) => {
            if (event.target instanceof Element && event.target.closest("[data-sonner-toaster]")) event.preventDefault();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            // The last conversation may have been erased, and the entry with it.
            void client.invalidateQueries({ queryKey: assistantKey });
            closedRef.current = true;
            // A link of the sheet opened another page, which already has the focus.
            if (document.activeElement !== document.body) return;
            // The row of "Mais" is gone with its sheet: the button of the top bar does the same, where there is one.
            const bar = barRef.current?.checkVisibility?.() === false ? null : barRef.current;
            (opener.current?.isConnected ? opener.current : (bar ?? shownTitle()))?.focus();
          }}
        >
          <SheetHeader className="flex-row items-start justify-between pr-14">
            <div className="space-y-1.5">
              <SheetTitle>{name}</SheetTitle>
              <SheetDescription>Usa o Claude, da Anthropic.</SheetDescription>
            </div>
            <div className="-mt-2 flex">
              {shown === null && (assistant?.accepted || assistant?.has_conversations) && (
                <Button variant="ghost" className="size-11" aria-label="Conversas" onClick={() => setConversation("")}>
                  <History aria-hidden />
                </Button>
              )}
              {canAsk && (shown !== null || chat.turns.length > 0 || chat.conversationId !== null) && (
                <Button variant="ghost" className="size-11" aria-label="Nova conversa" onClick={startNew}>
                  <SquarePen aria-hidden />
                </Button>
              )}
            </div>
          </SheetHeader>
          {assistant && shown === null && (!isOn || canAsk) ? (
            <ChatView
              key={chat.turn}
              chat={chat}
              assistant={assistant}
              height={height}
              isLow={isLow}
              onSamePage={() => setOpen(false)}
              onNew={startNew}
            />
          ) : (
            <div className="min-h-0 flex-1 overflow-y-auto px-4 pt-1 pb-6">
              {!assistant ? null : shown === null ? (
                <FirstUse outdated={assistant.text_version !== assistantTextVersion} onSamePage={onSamePage} />
              ) : shown ? (
                <>
                  <BackButton onClick={() => setConversation("")} />
                  <ConversationView id={shown} notice={{ assistant, onSamePage: () => setOpen(false), onReadText: showChat }} />
                </>
              ) : (
                <>
                  {isOn && <BackButton onClick={showChat} />}
                  <ConversationList
                    notice={{ assistant, onSamePage, onReadText: showChat }}
                    currentId={chat.conversationId}
                    onOpen={openConversation}
                    onErased={(id) => {
                      if (id === chat.conversationId) chat.open(null);
                    }}
                    onNew={startNew}
                  />
                </>
              )}
            </div>
          )}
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
        className="inline-flex min-h-11 items-center rounded-md text-sm text-primary underline md:min-h-0"
      >
        Ler o texto completo
      </Link>
      {accept.error && (
        <SaveFailure
          key={accept.submittedAt}
          error={accept.error}
          unconfirmed={maybeDone(accept.error, "o aceite foi registrado", "toque de novo em Continuar")}
        />
      )}
      <div className="grid grid-cols-2 gap-2 large-text:grid-cols-1">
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

const showsEntry = (assistant: Assistant | null | undefined) =>
  Boolean(assistant && (assistant.status === "on" || assistant.can_manage || assistant.has_conversations));

export function AssistantEntry({ place }: { place: keyof typeof places }) {
  const { data: assistant } = useAssistant();
  const opener = useContext(OpenerContext);
  if (!assistant || !opener || !showsEntry(assistant)) return null;
  const isOn = assistant.status === "on";

  const content = (
    <>
      <Sparkles className="size-5" aria-hidden />
      <span className={place === "bar" ? "sr-only" : undefined}>{name}</span>
    </>
  );
  const entry = isOn || !assistant.can_manage ? (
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

/** Opens the conversations of the person from a text, or is only the text for who has none to read. */
export function ConversationsLink({ children }: { children: React.ReactNode }) {
  const { data: assistant } = useAssistant();
  const opener = useContext(OpenerContext);
  if (!opener || !assistant?.has_conversations) return children;
  return (
    <button
      type="button"
      aria-haspopup="dialog"
      className="text-primary underline"
      onClick={(event) => opener.openFrom(event.currentTarget, "conversations")}
    >
      {children}
    </button>
  );
}

function descriptionOf(assistant: Assistant) {
  if (!assistant.can_manage) return "Veja o que é enviado e o que fica guardado.";
  return choosesPersonalBooks(assistant) ? "Ligue ou desligue, e escolha o que ela pode ler." : "Ligue ou desligue.";
}

export function AssistantSettingsRow() {
  const { data: assistant } = useAssistant();
  if (!assistant || (assistant.status !== "on" && !assistant.can_manage)) return null;
  return (
    <SettingsRow
      label={name}
      href={settingsPath}
      icon={Sparkles}
      description={descriptionOf(assistant)}
    />
  );
}
