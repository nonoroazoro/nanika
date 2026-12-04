import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Measure identical plain-text and Markdown publication workloads in standard Chromium.
 * Arrival cadence is synthetic and does not claim a physical 120 Hz display.
 * @param browser Owned browser session
 */
export async function measureMarkdown(browser: BrowserCommand): Promise<void>
{
    await browser("wait", ".markdown-body h1");
    await browser(
        "eval",
        String.raw`(async () => {
        const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
        const quantile = (values, q) => [...values].sort((a,b) => a-b)[Math.min(values.length-1, Math.floor(values.length*q))] ?? 0;
        const results = [];
        const viewport = document.querySelector('.fixture-scroll');
        const input = document.createElement('input'); input.setAttribute('aria-label','Performance input');
        input.style.cssText='position:fixed;top:0;right:0;width:100px'; document.body.append(input);
        for (const plain of [true, false]) for (const hz of [60,120]) for (const paragraphs of [2,160,1600]) {
            window.setMarkdownMode(plain);
            const base = '# Performance\n\n' + '**Stable** paragraph with [link](https://example.com).\n\n'.repeat(paragraphs);
            window.setMarkdown(base, true); await delay(250);
            const frames = [], echoes = [], longTasks = [];
            let running = true, last = performance.now();
            const frame = now => { frames.push(now-last); last=now; if(running) requestAnimationFrame(frame); };
            requestAnimationFrame(frame);
            const observer = new PerformanceObserver(list => longTasks.push(...list.getEntries().map(e => e.duration)));
            observer.observe({type:'longtask',buffered:false});
            const started = performance.now();
            for(let index=0; index<120; index++) {
                window.setMarkdown(base + '\n\n' + 'Stream **text**. '.repeat(index+1) + ' PERF_' + index, true);
                const time = performance.now();
                input.value = String(index); input.dispatchEvent(new Event('input', {bubbles:true}));
                requestAnimationFrame(() => echoes.push(performance.now()-time));
                viewport.scrollTop=1e8;
                await delay(1000/hz);
            }
            window.setMarkdown(base + '\n\n' + 'Stream **text**. '.repeat(120) + ' PERF_119', false);
            const published = performance.now();
            while(!viewport.textContent.includes('PERF_119') && performance.now()-published<5000) { viewport.scrollTop=1e8; await delay(16); }
            const tailLatency = performance.now()-published;
            if(!viewport.textContent.includes('PERF_119')) throw Error('Stream did not converge');
            await delay(100); running=false; observer.disconnect();
            results.push({renderer:plain?'existing-plain-text':'markdown',arrivalHz:hz,sourceChars:base.length,publications:120,durationMs:performance.now()-started,tailLatencyMs:tailLatency,frameP95Ms:quantile(frames,.95),inputToFrameP95Ms:quantile(echoes,.95),longTaskCount:longTasks.length,maxLongTaskMs:Math.max(0,...longTasks)});
        }
        input.remove();
        console.log('MARKDOWN_PERFORMANCE ' + JSON.stringify(results));
        return results;
    })()`
    );
}
