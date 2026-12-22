import { useQuery } from "@tanstack/react-query";
import { ApiError } from "@/lib/api/client";

export function useAccountEntry(enabled: boolean) {
  return useQuery({
    queryKey: ["account-entry"],
    enabled,
    queryFn: async () => {
      const response = await fetch(new URL("/api/opened-invitation", window.location.origin));
      if (response.ok) return "/convite";
      if (response.status === 404) return "/criar-conta";
      throw new ApiError(response);
    },
  });
}
