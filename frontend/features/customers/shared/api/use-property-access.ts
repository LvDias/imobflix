import { isInAgency, useCurrentUser } from "@/lib/session";

type OfAgency = { listing?: { can_edit: boolean } | null };

// An agency says it of each property. In an individual account it is the same for all.
export function useCanChangeProperty({ listing }: OfAgency) {
  const { canWrite } = usePropertyAccess();
  return listing ? listing.can_edit : canWrite;
}

export function usePropertyAccess() {
  const { data: user } = useCurrentUser();
  const can = (permission: string) =>
    Boolean(user?.properties_enabled && user.workspace?.permissions.includes(permission));
  const canRead = can("property:read");
  // Said by who reads, whether or not there is a property they cannot see.
  const seesOnlySome = Boolean(user?.properties_enabled && isInAgency(user) && !can("property:manage"));
  return {
    isOn: Boolean(user?.properties_enabled),
    canRead,
    canReadDevelopments: canRead && Boolean(user?.developments_enabled),
    canReadUnits: canRead && Boolean(user?.development_units_enabled),
    canWrite: Boolean(user?.can_register_properties),
    seesOnlySome,
    // What a customer looks for is compared with them.
    matchesCustomers: canRead && Boolean(user?.property_match_enabled),
    showsVisits: canRead && Boolean(user?.property_visits_enabled),
  };
}
