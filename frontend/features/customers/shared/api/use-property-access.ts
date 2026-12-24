import { useCurrentUser } from "@/lib/session";

export function usePropertyAccess() {
  const { data: user } = useCurrentUser();
  const can = (permission: string) =>
    Boolean(user?.properties_enabled && user.workspace?.permissions.includes(permission));
  return { canRead: can("property:read"), canWrite: can("property:write") };
}
