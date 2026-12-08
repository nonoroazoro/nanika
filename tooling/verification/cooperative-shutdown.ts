import { createInterface } from "node:readline";

import type { Interface } from "node:readline";

/**
 * Coordinates cooperative shutdown across process signals and stdin control messages.
 */
export interface CooperativeShutdown
{
    dispose(): void;
    readonly signal: AbortSignal;
}

interface SignalTarget
{
    on(event: "SIGINT" | "SIGTERM", listener: () => void): unknown;
    removeListener(event: "SIGINT" | "SIGTERM", listener: () => void): unknown;
}

/**
 * Listen for `SIGINT`, `SIGTERM`, stdin `"shutdown"` lines, and stdin closure,
 * aborting the exposed signal with the given reason when triggered.
 * @param reason Human-readable cancellation reason
 * @param options Optional signal and stream sources for testing
 */
export function createCooperativeShutdown(
    reason: string,
    options: {
        signalTarget?: SignalTarget;
        stdin?: NodeJS.ReadableStream;
    } = {}
): CooperativeShutdown
{
    const controller = new AbortController();
    const signalTarget = options.signalTarget ?? process;
    const stdin = options.stdin ?? process.stdin;
    const control: Interface = createInterface({ input: stdin });
    let disposed = false;

    const interrupt = (): void =>
    {
        if (!controller.signal.aborted)
        {
            controller.abort(new Error(reason));
        }
    };

    const onLine = (value: string): void =>
    {
        if (value === "shutdown")
        {
            interrupt();
        }
    };

    signalTarget.on("SIGINT", interrupt);
    signalTarget.on("SIGTERM", interrupt);
    control.on("line", onLine);
    control.on("close", interrupt);

    return {
        signal: controller.signal,
        dispose(): void
        {
            if (disposed)
            {
                return;
            }
            disposed = true;
            signalTarget.removeListener("SIGINT", interrupt);
            signalTarget.removeListener("SIGTERM", interrupt);
            control.removeAllListeners();
            control.close();
        }
    };
}
