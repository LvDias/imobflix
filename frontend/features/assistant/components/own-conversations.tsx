"use client";

import { useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { useCurrentUser } from "@/lib/session";
import { useConversations } from "../api/use-conversations";
import { BackButton, ConversationList, ConversationView } from "./conversations";

// Reading and erasing them stays open to who did not accept the new terms, when GET /assistant is closed.
export function OwnConversations() {
  const { data: user } = useCurrentUser();
  const { data: conversations } = useConversations(Boolean(user?.pending_terms?.active_workspace_id));
  const [open, setOpen] = useState(false);
  // "" is the list.
  const [conversation, setConversation] = useState("");
  // Whoever erases the last one still finds the button that opened the sheet, and the focus goes back to it.
  const [wasOpened, setWasOpened] = useState(false);
  if (!conversations?.length && !wasOpened) return null;
  return (
    <FormSheet
      trigger={
        <button type="button" className="inline-flex min-h-11 items-center text-sm text-primary underline">
          Suas conversas
        </button>
      }
      title="Ajuda com IA"
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setWasOpened(true);
        setConversation("");
      }}
    >
      {conversation ? (
        <div>
          <BackButton onClick={() => setConversation("")} />
          <ConversationView id={conversation} />
        </div>
      ) : (
        <ConversationList onOpen={setConversation} />
      )}
    </FormSheet>
  );
}
