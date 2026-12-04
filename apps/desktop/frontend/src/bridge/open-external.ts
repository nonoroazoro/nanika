import { openUrl } from "@tauri-apps/plugin-opener";

/**
 * Open a user-activated link through the launcher's scoped native URL capability.
 * @param url Validated web or mail destination
 */
export async function openExternalUrl(url: string): Promise<void>
{
    await openUrl(url);
}
