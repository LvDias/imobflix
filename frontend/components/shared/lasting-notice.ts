import { toast } from "sonner";
import type { ArrivalNotice } from "@/lib/session";

export const lastingNotice = {
  duration: Infinity,
  action: { label: "Fechar", onClick: () => {} },
  classNames: { actionButton: "h-11! md:h-9!" },
};

let last: { notice: ArrivalNotice; isShown: () => boolean } | undefined;

// Returns whether the notice is still on the screen.
export function showNotice(notice: ArrivalNotice) {
  const id = show(notice);
  const isShown = () => toast.getToasts().some((shown) => shown.id === id);
  last = { notice, isShown };
  return isShown;
}

// For a new document that the person did not ask for: it shows again what they may still be reading.
export const noticeOnScreen = () => (last?.isShown() ? last.notice : undefined);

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
