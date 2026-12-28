import { useRouter } from "next/navigation";

type HistoryWindow = Window & {
  navigation?: { currentEntry: { index: number } | null; entries: () => { url: string | null }[] };
};

function cameFrom(path: string) {
  const { navigation }: HistoryWindow = window;
  const index = navigation?.currentEntry?.index ?? 0;
  const previous = navigation?.entries()[index - 1]?.url;
  return Boolean(previous) && new URL(String(previous)).pathname === path.split("?")[0];
}

// Returns to the list as it was, with its filters and page, when the person came from it.
export function useBackToList(path: string) {
  const router = useRouter();
  return {
    onClick(event: React.MouseEvent) {
      // The question about what was typed already held this click.
      if (event.defaultPrevented) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || !cameFrom(path)) return;
      event.preventDefault();
      router.back();
    },
    leave() {
      if (cameFrom(path)) router.back();
      else router.replace(path);
    },
  };
}
