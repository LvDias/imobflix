import { useState } from "react";

export function useActionId() {
  const [ids] = useState(() => new Map<string, string>());
  return (content: unknown) => {
    const key = JSON.stringify(content);
    const id = ids.get(key) ?? crypto.randomUUID();
    ids.set(key, id);
    return id;
  };
}
