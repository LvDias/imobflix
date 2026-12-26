import { useEffect, useState } from "react";

// As long as the second press of a double click takes.
const doubleClick = 500;

// For the main button of a step, which is born where the one just pressed was: a double press would skip a step unseen, or
// save. Really disabled, so that Enter in a field waits too. The focus is already on the title of the step.
export function useEarlyStep<Step>(current: Step, first: Step = current) {
  const [ready, setReady] = useState(first);
  useEffect(() => {
    const timer = setTimeout(() => setReady(() => current), doubleClick);
    return () => clearTimeout(timer);
  }, [current]);
  return ready !== current;
}
