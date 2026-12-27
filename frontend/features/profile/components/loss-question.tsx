import { useWhenClosed } from "@/components/shared/confirm-dialog";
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
  const { closed, onClosed } = useWhenClosed();
  if (!held) return null;
  const close = () => onHeldChange({ ...held, isOpen: false });
  return (
    <LeaveDialog
      open={held.isOpen}
      onStay={close}
      onLeave={() => {
        void closed().then(held.go);
        close();
      }}
      fallbackFocus={fallbackFocus}
      staysAfterLeaving
      onClosed={onClosed}
      title={held.title}
      description={held.description}
      leaveLabel="Mudar e salvar"
    />
  );
}
