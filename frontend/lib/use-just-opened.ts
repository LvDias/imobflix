import { useEarlyStep } from "./use-early-step";

// For the button that acts in a question or in a sheet, which opens under the press that asked for it. Not really disabled:
// it can have the focus from the start.
// `test/setup.ts` turns it off in the other unit tests.
export const useJustOpened = () => useEarlyStep(true, false);
