"use client";

import { ChangeCaptor } from "./change-captor";
import { ChangeSide } from "./change-side";

export function CaptorActions(props: React.ComponentProps<typeof ChangeCaptor>) {
  return (
    <>
      <ChangeCaptor {...props} />
      <ChangeSide {...props} />
    </>
  );
}
