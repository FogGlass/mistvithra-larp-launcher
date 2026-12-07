import type { Relation, UpdateActivity } from "../types";

/**
 * The status shown for the updater.
 *
 * The text comes from the *comparison* (`relation`), which the backend derives
 * from a numeric SemVer compare on every change. It is deliberately not a stored
 * flag: a stale "up to date" status used to sit next to a newer release and
 * contradict it. `activity` only takes over while a transfer or a failure is in
 * progress, and even then it never asserts a version relationship.
 */

export type StatusTone = "ok" | "warn" | "error" | "neutral" | "info";

export interface StatusInput {
  relation: Relation;
  activity: UpdateActivity;
  latestVersion: string;
  versionUncertain: boolean;
}

export interface StatusView {
  /** i18n key of the badge text. */
  key: string;
  tone: StatusTone;
}

export function statusView(state: StatusInput): StatusView {
  switch (state.activity) {
    case "failed":
      return { key: "update.activityFailed", tone: "error" };
    case "blocked":
      return { key: "update.statusBlocked", tone: "warn" };
    case "deferred":
      return { key: "update.statusDeferred", tone: "neutral" };
    case "checking":
      return { key: "update.statusChecking", tone: "neutral" };
    case "downloading":
      return { key: "update.statusDownloading", tone: "warn" };
    case "applying":
      return { key: "update.statusApplying", tone: "warn" };
    default:
      break;
  }

  // An executable that was swapped without a readable version: say so plainly.
  if (state.versionUncertain) {
    return { key: "update.relUnknownModified", tone: "warn" };
  }
  // No release information yet (never checked, or the check is deferred): that is
  // "not checked", not "unknown version".
  if (!state.latestVersion) {
    return { key: "update.statusIdle", tone: "neutral" };
  }
  switch (state.relation) {
    case "newer":
      return { key: "update.relNewer", tone: "warn" };
    case "equal":
      return { key: "update.relEqual", tone: "ok" };
    case "older":
      return { key: "update.relOlder", tone: "info" };
    default:
      return { key: "update.relUnknown", tone: "neutral" };
  }
}

/** Whether the launcher may nag about this release. Skipping only changes this. */
export function shouldPrompt(state: Pick<StatusInput, "relation"> & { skipped: boolean }): boolean {
  return state.relation === "newer" && !state.skipped;
}

/** Whether a download/apply action makes sense for the current state. */
export function canApplyRelease(relation: Relation): boolean {
  return relation === "newer";
}
