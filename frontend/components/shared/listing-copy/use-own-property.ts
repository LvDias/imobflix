import { useQuery } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";

// Under the key of "Meu site", whose watch lives in every page and takes them away with the access.
// As the draft, never one of before: the check would say that an older price or district was read.
export const useOwnProperty = (id: string) =>
  useQuery({
    queryKey: ["my-site", "property", id],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}", { params: { path: { id } }, signal })),
    gcTime: 0,
  });

// Only what the others see of it, and how the check of the CRECI is: the rest is private, and stays out of this cache.
export const useOwnBroker = () =>
  useQuery({
    queryKey: ["my-site", "profile"],
    queryFn: async ({ signal }) => {
      const profile = await answer(api.GET("/api/profile", { signal }));
      return { ...profile.public, check_state: profile.creci_check?.state };
    },
  });
