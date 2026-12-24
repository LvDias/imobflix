import { useState } from "react";

// The code of an attempt to register: the same content sent again by the same form repeats it, and the API answers what it
// already saved.
export function useActionId() {
  const [ids] = useState(() => new Map<string, string>());
  return (content: unknown) => {
    const key = JSON.stringify(content);
    const id = ids.get(key) ?? crypto.randomUUID();
    ids.set(key, id);
    return id;
  };
}
