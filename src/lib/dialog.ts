import { open } from "@tauri-apps/plugin-dialog";

/** Native folder picker; returns null when the user cancels. */
export async function pickFolder(defaultPath?: string): Promise<string | null> {
  const result = await open({
    directory: true,
    multiple: false,
    title: undefined,
    defaultPath: defaultPath && defaultPath.length > 0 ? defaultPath : undefined,
  });
  if (Array.isArray(result)) return result[0] ?? null;
  return result ?? null;
}
