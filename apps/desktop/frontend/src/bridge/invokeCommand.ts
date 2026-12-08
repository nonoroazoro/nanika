import { invoke } from "@tauri-apps/api/core";

import type { CommandContract, ShellCommand } from "../generated/CommandContract";

/**
 * Invoke a registered shell IPC command with argument and return types verified
 * against the Rust-generated {@link CommandContract}.
 *
 * @param command Command name registered in Rust command manifest
 * @param args Serialized command arguments matching the contract
 */
export async function invokeCommand<K extends ShellCommand>(
    command: K,
    ...args: Record<string, never> extends CommandContract[K]["args"] ? [] : [CommandContract[K]["args"]]
): Promise<CommandContract[K]["result"]>
{
    return args.length === 0 ? invoke(command) : invoke(command, args[0]);
}
