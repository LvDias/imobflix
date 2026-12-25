"use client";

import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropPropertiesLeftBehind, isOfProperties, readPropertiesAgain } from "../api/forget-properties";

const properties = { isOfArea: isOfProperties, drop: dropPropertiesLeftBehind, readAgain: readPropertiesAgain };

// The page of a property does the rest for the one on the screen.
export function PropertiesWatch() {
  useAccessWatch(properties);
  return null;
}
