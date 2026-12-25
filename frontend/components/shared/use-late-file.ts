import { useEffect, useState } from "react";

// The library of charts is heavy, and the menu loads its pages ahead in every page: only who sees a chart downloads it.
// Without connection, or after a deploy, the file may not come. `load` stays the same between draws.
export function useLateFile<File>(load: () => Promise<File>) {
  const [loaded, setLoaded] = useState<File>();
  const [failed, setFailed] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    let isCurrent = true;
    async function read() {
      try {
        const file = await load();
        if (isCurrent) setLoaded(() => file);
      } catch {
        if (!isCurrent) return;
        setFailed(true);
        setRetrying(false);
      }
    }
    void read();
    return () => {
      isCurrent = false;
    };
  }, [load, turn]);
  function retry() {
    setRetrying(true);
    setTurn((last) => last + 1);
  }
  return { loaded, failed, retrying, retry };
}
