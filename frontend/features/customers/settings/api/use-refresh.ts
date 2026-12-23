import { useQueryClient, type QueryKey } from "@tanstack/react-query";

export function useRefresh(first: QueryKey) {
  const queryClient = useQueryClient();
  return async () => {
    await queryClient.invalidateQueries({ queryKey: first });
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey }) => !first.every((part, index) => queryKey[index] === part),
    });
  };
}
