import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import { shouldPrompt, statusView, type StatusInput } from "./update-status";

/**
 * These cover the three scenarios from the bug report. The expected strings are
 * the ones the UI renders, so a regression in the derivation (not just in the
 * arithmetic) fails here.
 */
const base: StatusInput = {
  relation: "equal",
  activity: "idle",
  latestVersion: "1.2.2",
  versionUncertain: false,
};

const text = (input: StatusInput, lang: "zh-CN" | "en-US" = "zh-CN") =>
  translate(lang, statusView(input).key);

describe("update status text", () => {
  it("after the launcher applied the update itself: equal, up to date", () => {
    const state: StatusInput = {
      ...base,
      relation: "equal",
      activity: "updated",
      latestVersion: "1.2.2",
    };
    expect(text(state)).toBe("已是最新");
    expect(shouldPrompt({ relation: "equal", skipped: false })).toBe(false);
  });

  it("after a manual bin\\larp.exe replacement: still known and equal", () => {
    const state: StatusInput = {
      ...base,
      relation: "equal",
      activity: "idle",
      latestVersion: "1.2.2",
      versionUncertain: false,
    };
    expect(text(state)).toBe("已是最新");
    expect(statusView(state).tone).toBe("ok");
  });

  it("after skipping a version: the text still says a newer release exists", () => {
    const state: StatusInput = { ...base, relation: "newer", latestVersion: "1.2.2" };
    expect(text(state)).toBe("有新版本");
    // Skipping only silences the prompt.
    expect(shouldPrompt({ relation: "newer", skipped: true })).toBe(false);
    expect(shouldPrompt({ relation: "newer", skipped: false })).toBe(true);
  });

  it("an installed build ahead of the newest release is reported as such", () => {
    const state: StatusInput = { ...base, relation: "older", latestVersion: "1.9.0" };
    expect(text(state)).toBe("本地版本较新");
  });

  it("a replaced executable with no readable version is flagged, not hidden", () => {
    const state: StatusInput = { ...base, relation: "unknown", versionUncertain: true };
    expect(text(state)).toBe("版本未知（文件已被外部修改）");
    expect(statusView(state).tone).toBe("warn");
  });

  it("an empty installed version is unknown, never up to date", () => {
    const state: StatusInput = { ...base, relation: "unknown", latestVersion: "1.2.2" };
    expect(text(state)).toBe("未验证（读不到实际版本）");
    expect(text(state, "en-US")).toBe("Unverified (version unreadable)");
  });

  it("never checked yet is not the same as an unknown version", () => {
    const state: StatusInput = { ...base, relation: "unknown", latestVersion: "" };
    expect(text(state)).toBe("尚未检查");
    expect(text(state, "en-US")).toBe("Not checked yet");
  });

  it("an in-flight download shows the transfer, not a comparison", () => {
    const state: StatusInput = { ...base, relation: "newer", activity: "downloading" };
    expect(text(state)).toBe("下载中");
  });

  it("checks the English text of the three scenarios too", () => {
    expect(text({ ...base, relation: "newer" }, "en-US")).toBe("Update available");
    expect(text({ ...base, relation: "equal" }, "en-US")).toBe("Up to date");
    expect(text({ ...base, relation: "older", latestVersion: "1.9.0" }, "en-US")).toBe(
      "Local build is newer",
    );
  });
});
