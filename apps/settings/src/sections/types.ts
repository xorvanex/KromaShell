import type { Config, Patch } from "../config";

export type ChangeConfig = (patch: Patch<Config>) => void;
export type CheckState = "idle" | "checking" | "current" | "failed";
