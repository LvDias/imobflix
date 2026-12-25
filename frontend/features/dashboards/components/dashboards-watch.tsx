"use client";

import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropDashboardsLeftBehind, isOfDashboards, readDashboardsAgain } from "../api/use-dashboard";

const dashboards = { isOfArea: isOfDashboards, drop: dropDashboardsLeftBehind, readAgain: readDashboardsAgain };

export function DashboardsWatch() {
  useAccessWatch(dashboards);
  return null;
}
