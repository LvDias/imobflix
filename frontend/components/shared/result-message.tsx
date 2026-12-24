"use client";

import { useState } from "react";

export function ResultMessage({ scope, text }: { scope: string; text: string | undefined }) {
  const [message, setMessage] = useState({ scope, text: "" });
  const current = message.scope === scope;
  if (!current && text !== undefined) setMessage({ scope, text });
  return (
    <p role="status" className="sr-only">
      {current && message.text}
    </p>
  );
}
