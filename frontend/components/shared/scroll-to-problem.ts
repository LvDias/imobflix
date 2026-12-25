import { useCallback, useRef } from "react";

// For what was sent while the person may be doing something else: the focus stays where it is, and the page only
// moves when the person is still at the button that sent it. Safari leaves the focus of a click around the button.
export function scrollToProblem(button: HTMLElement | null, problem: HTMLElement | null) {
  if (!button || !document.activeElement?.contains(button)) return;
  const { top, bottom } = button.getBoundingClientRect();
  if (bottom > 0 && top < window.innerHeight) problem?.scrollIntoView({ block: "nearest" });
}

// `press` goes in the click that may end in a problem, and `showProblem` is the ref of what tells it.
export function useProblemInSight() {
  const pressed = useRef<HTMLElement>(null);
  const press = useCallback((button: HTMLElement) => {
    pressed.current = button;
  }, []);
  const showProblem = useCallback((problem: HTMLElement | null) => {
    if (!problem) return;
    scrollToProblem(pressed.current, problem);
    pressed.current = null;
  }, []);
  return { press, showProblem };
}
