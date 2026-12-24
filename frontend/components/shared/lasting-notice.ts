import { toast } from "sonner";
import type { ArrivalNotice } from "@/lib/session";

export const lastingNotice = {
  duration: Infinity,
  action: { label: "Fechar", onClick: () => {} },
  classNames: { actionButton: "h-11! md:h-9!" },
};

export function showNotice(notice: ArrivalNotice) {
  if (typeof notice === "string") toast.success(notice);
  else if ("warning" in notice) toast.warning(notice.warning, lastingNotice);
  else {
    const { label, href } = notice.link;
    toast.success(notice.text, {
      duration: 10_000,
      action: { label, onClick: () => window.location.assign(href) },
      classNames: lastingNotice.classNames,
    });
  }
}
