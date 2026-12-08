import { EventEmitter } from "node:events";
import { PassThrough } from "node:stream";
import { describe, expect, test } from "vitest";

import { createCooperativeShutdown } from "../../verification/cooperative-shutdown.ts";

describe("createCooperativeShutdown", () =>
{
    test("aborts with reason when stdin emits a shutdown line", async () =>
    {
        const signalTarget = new EventEmitter();
        const stdin = new PassThrough();
        const shutdown = createCooperativeShutdown("Stopped by harness", { signalTarget, stdin });

        try
        {
            expect(shutdown.signal.aborted).toBe(false);
            stdin.write("ignore-me\nshutdown\n");
            await new Promise<void>(resolve =>
            {
                setImmediate(resolve);
            });
            expect(shutdown.signal.aborted).toBe(true);
            expect((shutdown.signal.reason as Error).message).toBe("Stopped by harness");
        }
        finally
        {
            shutdown.dispose();
        }
    });

    test("aborts when stdin closes unexpectedly", async () =>
    {
        const signalTarget = new EventEmitter();
        const stdin = new PassThrough();
        const shutdown = createCooperativeShutdown("Parent stdin closed", { signalTarget, stdin });

        try
        {
            stdin.end();
            await new Promise<void>(resolve =>
            {
                setImmediate(resolve);
            });
            expect(shutdown.signal.aborted).toBe(true);
            expect((shutdown.signal.reason as Error).message).toBe("Parent stdin closed");
        }
        finally
        {
            shutdown.dispose();
        }
    });

    test("aborts on SIGINT or SIGTERM and detaches all listeners on dispose", () =>
    {
        const signalTarget = new EventEmitter();
        const stdin = new PassThrough();
        const shutdown = createCooperativeShutdown("Signal stop", { signalTarget, stdin });

        expect(signalTarget.listenerCount("SIGINT")).toBe(1);
        expect(signalTarget.listenerCount("SIGTERM")).toBe(1);

        signalTarget.emit("SIGTERM");
        expect(shutdown.signal.aborted).toBe(true);
        expect((shutdown.signal.reason as Error).message).toBe("Signal stop");

        shutdown.dispose();
        shutdown.dispose();
        expect(signalTarget.listenerCount("SIGINT")).toBe(0);
        expect(signalTarget.listenerCount("SIGTERM")).toBe(0);

        const lateTarget = new EventEmitter();
        const lateStdin = new PassThrough();
        const disposedEarly = createCooperativeShutdown("Early dispose", {
            signalTarget: lateTarget,
            stdin: lateStdin
        });
        disposedEarly.dispose();
        lateTarget.emit("SIGINT");
        lateStdin.end();
        expect(disposedEarly.signal.aborted).toBe(false);
    });
});
