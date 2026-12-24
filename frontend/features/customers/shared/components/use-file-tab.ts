import { useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";

// The tab opens with the click, before the address comes: after it the browser would block the tab.
export function useFileTab(readAddress: () => Promise<string>, onGone: () => Promise<unknown>) {
  const [opening, setOpening] = useState(false);

  async function open() {
    if (opening) return;
    const tab = window.open("", "_blank");
    if (tab) tab.opener = null;
    setOpening(true);
    try {
      const url = await readAddress();
      if (!tab) throw new Error("The browser refused the new tab");
      tab.location.replace(url);
    } catch (error) {
      tab?.close();
      const limited = error instanceof ApiError && error.status === 429;
      toast.error(limited ? failureText(error) : "Não foi possível abrir o arquivo.");
      if (error instanceof ApiError && error.status === 404) void onGone();
    } finally {
      setOpening(false);
    }
  }

  return { opening, open: () => void open() };
}
