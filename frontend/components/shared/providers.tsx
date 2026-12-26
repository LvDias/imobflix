"use client";

import { useEffect, useState } from "react";
import { MutationCache, onlineManager, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { NuqsAdapter } from "nuqs/adapters/next/app";
import { ThemeProvider } from "next-themes";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { TermsOutdatedError } from "@/lib/api/send";
import { currentUserKey, takeArrivalNotice } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import { showNotice } from "./lasting-notice";
import { PersonWatch } from "./person-watch";
import { useQuietHiddenFields } from "./use-quiet-hidden-fields";
import { useReadingOnReturn } from "./use-reading-on-return";

export function createQueryClient() {
  const recheckUser = (error: Error) => {
    const refused = error instanceof ApiError && (error.status === 401 || error.status === 403);
    if (refused && queryClient.getQueryState(currentUserKey)?.status === "success") {
      void queryClient.invalidateQueries({ queryKey: currentUserKey });
    }
  };
  const queryClient = new QueryClient({
    queryCache: new QueryCache({ onError: recheckUser }),
    mutationCache: new MutationCache({ onError: recheckUser }),
    defaultOptions: {
      queries: {
        retry: (count, error) =>
          !((error instanceof ApiError && error.status < 500) || error instanceof TermsOutdatedError) && count < 2,
      },
      // Without network, what the person sends fails at once: waiting, it would leave by itself long after, on another page.
      mutations: { networkMode: "always" },
    },
  });
  return queryClient;
}

// Above the bottom bar and the button that floats over it (`floatingAction`). In rem, because both grow with the text.
const aboveBottomBar = { bottom: "calc(8.5rem + env(safe-area-inset-bottom))" };
// Above the buttons of an open sheet, which stands on the same side: a notice that stays would hide "Salvar".
const aboveSheetFooter = { bottom: "6rem" };

export function Providers({ children, nonce }: { children: React.ReactNode; nonce?: string }) {
  const [queryClient] = useState(createQueryClient);
  const desktop = useMediaQuery("(min-width: 1024px)");
  useQuietHiddenFields();
  useNetworkOnReturn();
  useReadingOnReturn();
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem disableTransitionOnChange nonce={nonce}>
      <QueryClientProvider client={queryClient}>
        <PersonWatch>
          <NuqsAdapter>{children}</NuqsAdapter>
          {/* Inside, so that a page that stopped shows no notice of the request it cancelled. */}
          <Toaster
            position={desktop ? "bottom-right" : "bottom-center"}
            offset={desktop ? aboveSheetFooter : aboveBottomBar}
            mobileOffset={aboveBottomBar}
          />
        </PersonWatch>
        <ArrivalNotice />
      </QueryClientProvider>
    </ThemeProvider>
  );
}

// A phone that slept may miss the event that says that the network is back, and every reading would go on waiting. Only this
// way: `navigator.onLine` may say no by mistake.
function useNetworkOnReturn() {
  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState === "visible" && navigator.onLine) onlineManager.setOnline(true);
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, []);
}

function ArrivalNotice() {
  useEffect(() => {
    const notice = takeArrivalNotice();
    if (notice) showNotice(notice);
  }, []);
  return null;
}
