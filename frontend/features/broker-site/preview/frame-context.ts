import { createContext } from "react";

// Where a dialog of the site opens: the preview on a phone is drawn in a frame. Null: in the page itself.
export const FrameContext = createContext<HTMLElement | null>(null);
