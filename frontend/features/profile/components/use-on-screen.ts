import { useEffect, useRef } from "react";

// Whether this is still on the screen when an answer arrives. Also when Next only hides the page.
export function useOnScreen() {
  const isOnScreen = useRef(false);
  useEffect(() => {
    isOnScreen.current = true;
    return () => {
      isOnScreen.current = false;
    };
  }, []);
  return isOnScreen;
}
