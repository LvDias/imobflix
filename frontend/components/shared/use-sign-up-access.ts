import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";

async function readSignUpAccess(signal: AbortSignal) {
  const { data } = await api.GET("/api/sign-ups", { signal });
  if (!data) return "unknown";
  if (data.data.open) return "open";
  const invitation = await api.GET("/api/opened-invitation", { signal });
  if (invitation.data) return "invited";
  return invitation.response.status === 404 ? "closed" : "unknown";
}

// closed: only whoever opened an invitation in this browser may sign up.
// unknown is an answer, not an error: the page shows the form, because the server refuses by itself. An error would be
// asked again when the person comes back to the tab, and the form would leave the screen with what was typed.
export function useSignUpAccess(isAsked = true) {
  return useQuery({
    queryKey: ["sign-up", "access"],
    networkMode: "always",
    staleTime: Infinity,
    enabled: isAsked,
    queryFn: () => readSignUpAccess(AbortSignal.timeout(5_000)).catch(() => "unknown" as const),
  });
}
