"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { useCurrentUser } from "@/lib/session";
import { dropPropertiesLeftBehind, forgetForbidden } from "../api/forget-properties";

// The readings of a property outlive the 5 minutes of the cache, but not the access of the person who read them.
export function PropertiesWatch() {
  const queryClient = useQueryClient();
  const workspace = useCurrentUser().data?.workspace;
  const known = useRef(workspace);

  useEffect(() => forgetForbidden(queryClient), [queryClient]);
  // It leaves with every page when the account is gone, and could not compare the access if the account came back. After
  // the pages stop listening, which happens only when all of them left.
  useEffect(() => () => void setTimeout(() => dropPropertiesLeftBehind(queryClient)), [queryClient]);
  useEffect(() => {
    const before = known.current;
    if (!workspace) return;
    known.current = workspace;
    // Another account opens another document.
    if (before?.id !== workspace.id) return;
    const hasLost = before.permissions.some((permission) => !workspace.permissions.includes(permission));
    if (hasLost || before.role !== workspace.role) dropPropertiesLeftBehind(queryClient);
  }, [queryClient, workspace]);
  return null;
}
