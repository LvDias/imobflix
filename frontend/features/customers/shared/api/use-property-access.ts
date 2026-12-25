import { useCurrentUser } from "@/lib/session";

export function usePropertyAccess() {
  const { data: user } = useCurrentUser();
  const can = (permission: string) =>
    Boolean(user?.properties_enabled && user.workspace?.permissions.includes(permission));
  const canRead = can("property:read");
  return { canRead, canReadDevelopments: canRead && Boolean(user?.developments_enabled), canWrite: Boolean(user?.can_register_properties) };
}
