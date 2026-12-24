"use client";

import { useEffect, useState } from "react";
import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { NuqsAdapter } from "nuqs/adapters/next/app";
import { ThemeProvider } from "next-themes";
import { toast } from "sonner";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { TermsOutdatedError } from "@/lib/api/send";
import { currentUserKey, takeArrivalNotice } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import { lastingNotice } from "./lasting-notice";
import { PersonWatch } from "./person-watch";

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
    },
  });
  return queryClient;
}

export function Providers({ children, nonce }: { children: React.ReactNode; nonce?: string }) {
  const [queryClient] = useState(createQueryClient);
  const desktop = useMediaQuery("(min-width: 1024px)");
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem disableTransitionOnChange nonce={nonce}>
      <QueryClientProvider client={queryClient}>
        <PersonWatch>
          <NuqsAdapter>{children}</NuqsAdapter>
          {/* Inside, so that a page that stopped shows no notice of the request it cancelled. */}
          <Toaster
            position={desktop ? "bottom-right" : "bottom-center"}
            offset={desktop ? undefined : { bottom: 88 }}
            mobileOffset={{ bottom: 88 }}
          />
        </PersonWatch>
        <ArrivalNotice />
      </QueryClientProvider>
    </ThemeProvider>
  );
}

function ArrivalNotice() {
  useEffect(() => {
    const notice = takeArrivalNotice();
    if (!notice) return;
    if (typeof notice === "string") {
      toast.success(notice);
      return;
    }
    toast.warning(notice.warning, lastingNotice);
  }, []);
  return null;
}
