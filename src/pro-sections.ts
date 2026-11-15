import type { ComponentType } from "react";
import { BackupSection as Backup } from "./vault-pro/BackupSection";
import { LicenseSection as License } from "./vault-pro/LicenseSection";
import { WatchdogSection as Watchdog } from "./vault-pro/WatchdogSection";

// Pro-edition UI sections — resolved by the export pipeline.
// In the private repo this module re-exports the real implementations from
// `vault-pro/`; in the open-source export it is replaced by a stub that
// exports `null`, so free builds render upgrade gates instead.
export const WatchdogSection: ComponentType | null = Watchdog;
export const BackupSection: ComponentType | null = Backup;
export const LicenseSection: ComponentType | null = License;
