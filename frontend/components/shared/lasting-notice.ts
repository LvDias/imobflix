import { toast } from "sonner";
import type { ArrivalNotice } from "@/lib/session";

export const lastingNotice = {
  duration: Infinity,
  action: { label: "Fechar", onClick: () => {} },
  classNames: { actionButton: "h-11! md:h-9!" },
};

// Returns whether the notice is still on the screen.
export function showNotice(notice: ArrivalNotice) {
  const id = show(notice);
  return () => toast.getToasts().some((shown) => shown.id === id);
}

function show(notice: ArrivalNotice) {
  if (typeof notice === "string") return toast.success(notice);
  if ("warning" in notice) return toast.warning(notice.warning, lastingNotice);
  const { label, href } = notice.link;
  return toast.success(notice.text, {
    duration: 10_000,
    action: { label, onClick: () => window.location.assign(href) },
    classNames: lastingNotice.classNames,
  });
}
