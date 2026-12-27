import { LeaveDialog } from "@/components/shared/leave-dialog";
import type { Loss } from "./creci-check";

export type HeldChange = Loss & { isOpen: boolean; go: () => void };

export function LossQuestion({
  held,
  onHeldChange,
  fallbackFocus,
}: {
  held: HeldChange | undefined;
  onHeldChange: (held: HeldChange) => void;
  fallbackFocus: React.RefObject<HTMLElement | null>;
}) {
  if (!held) return null;
  const close = () => onHeldChange({ ...held, isOpen: false });
  return (
    <LeaveDialog
      open={held.isOpen}
      onStay={close}
      onLeave={() => {
        close();
        held.go();
      }}
      fallbackFocus={fallbackFocus}
      staysAfterLeaving
      title={held.title}
      description={held.description}
      leaveLabel="Mudar e salvar"
    />
  );
}
