import { Eye } from "lucide-react";
import type { SeenProperty } from "../api/use-linked-owners";

export function FollowedNote({ children }: { children: React.ReactNode }) {
  return (
    <p className="flex items-start gap-2 text-sm">
      <Eye className="mt-0.5 size-4 shrink-0" aria-hidden />
      <span className="min-w-0 wrap-anywhere">{children}</span>
    </p>
  );
}

// Before the link exists. Nothing for a captor who sees the deal: as an admin, or as one of its assignees.
export function CaptorWillFollow({
  property: { listing },
  assignees = [],
}: {
  property: SeenProperty;
  // Of the deal. A new one has only who creates it.
  assignees?: { id: string }[];
}) {
  const id = listing?.following_captor_id;
  if (!id || listing.is_captor || assignees.some((assignee) => assignee.id === id)) return null;
  return (
    <FollowedNote>
      <strong className="font-semibold">{listing.captor?.name ?? "Quem capta o imóvel"} vai acompanhar este negócio:</strong>{" "}
      vê a etapa, a data, o primeiro nome do comprador e a inicial do sobrenome. Não vê contato, valor nem anotações.
    </FollowedNote>
  );
}
