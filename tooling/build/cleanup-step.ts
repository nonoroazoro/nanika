import { stripVTControlCharacters } from "node:util";

const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/**
 * Shows terminal activity in place; redirected output contains only operation boundaries.
 *
 * @param label Current operation and path
 * @param execute Operation to observe
 */
export async function cleanupStep<T>(label: string, execute: () => Promise<T>): Promise<T>
{
    const started = performance.now();
    const elapsed = () => `${((performance.now() - started) / 1000).toFixed(1)}s`;
    const terminal = process.stdout.isTTY;
    const frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let frame = 0;
    const render = () =>
    {
        _render(`${frames[frame++ % frames.length]} ${label} (${elapsed()})`);
    };
    if (terminal)
    {
        render();
    }
    else
    {
        console.log(`Starting: ${label}`);
    }
    const timer = terminal ? setInterval(render, 80) : undefined;
    const finish = (status: string) =>
    {
        clearInterval(timer);
        if (terminal)
        {
            process.stdout.write("\r\u001b[2K");
        }
        console.log(`${status}: ${label} (${elapsed()})`);
    };
    try
    {
        const result = await execute();
        finish("Done");
        return result;
    }
    catch (error)
    {
        finish("Failed");
        throw error;
    }
    finally
    {
        clearInterval(timer);
    }
}

function _render(text: string): void
{
    const characters = Array.from(
        segmenter.segment(stripVTControlCharacters(text).replace(/[\r\n\t]/g, " ")),
        part => part.segment
    );
    // Stay on one physical line, including narrow terminals and wide path characters.
    const width = Math.max(0, (process.stdout.columns || 80) - 1);
    while (Bun.stringWidth(characters.join("")) > width)
    {
        characters.pop();
    }
    process.stdout.write(`\r\u001b[2K${characters.join("")}`);
}
