import { useRouter } from "next/navigation";

export const dealsPath = "/negocios";

type HistoryWindow = Window & {
  navigation?: { currentEntry: { index: number } | null; entries: () => { url: string | null }[] };
};

function cameFromDeals() {
  const { navigation }: HistoryWindow = window;
  const index = navigation?.currentEntry?.index ?? 0;
  const previous = navigation?.entries()[index - 1]?.url;
  return Boolean(previous) && new URL(String(previous)).pathname === dealsPath;
}

export function useBackToDeals() {
  const router = useRouter();
  return {
    onClick(event: React.MouseEvent) {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || !cameFromDeals()) return;
      event.preventDefault();
      router.back();
    },
    leave() {
      if (cameFromDeals()) router.back();
      else router.replace(dealsPath);
    },
  };
}
