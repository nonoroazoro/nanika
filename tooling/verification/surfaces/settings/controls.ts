import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";
import { verifyScrollGutters } from "../../scroll-area.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies language switching layout across desktop and compact viewports.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyLanguageLayout(browser: BrowserCommand, output: string): Promise<void>
{
    for (const [width, height, reduced] of [[920, 680, false], [620, 520, false], [620, 520, true]] as const)
    {
        await openSurface(browser, "?surface=settings&state=language-layout");
        await browser("set", "viewport", String(width), String(height));
        await browser("set", "media", "dark", ...(reduced ? ["reduced-motion"] : []));
        await browser("find", "role", "button", "click", "--name", "General", "--exact");
        await browser(
            "eval",
            `document.fonts.ready.then(() => {
            const first = document.querySelector('.general-page .row');
            const language = first?.querySelector('[role=combobox][aria-label="Language"]');
            if (!language || first.closest('section').querySelector('h2')) throw new Error('Language must be the first standalone setting');
            if (language.getBoundingClientRect().bottom > innerHeight) throw new Error('Language is not immediately visible');
            return true;
        })`
        );
        for (
            const [label, option, locale] of [["Language", "Follow System", "zh-Hans"], [
                "语言",
                "English",
                "en"
            ]] as const
        )
        {
            await browser("find", "role", "combobox", "click", "--name", label, "--exact");
            await verifyScrollGutters(browser);
            await browser(
                "eval",
                `(() => {
                const trigger = document.querySelector('[role=combobox][aria-label="${label}"]');
                const controls = [...document.querySelectorAll('.general-page fieldset button')];
                const rect = element => { const {x,y,width,height} = element.getBoundingClientRect(); return {x,y,width,height}; };
                const sample = () => ({text: trigger.textContent.trim(), rect: rect(trigger), controls: controls.map(rect)});
                const state = window.languageLayout = { trigger, controls, initial: sample(), frames: [], done: false };
                const started = performance.now();
                const frame = () => {
                    state.frames.push(sample());
                    if (performance.now() - started < 700) requestAnimationFrame(frame);
                    else state.done = true;
                };
                requestAnimationFrame(frame);
                return state.initial;
            })()`
            );
            await browser("find", "role", "option", "click", "--name", option, "--exact");
            await browser(
                "wait",
                "--fn",
                `window.languageLayout.done && document.documentElement.lang === '${locale}'`
            );
            await browser(
                "eval",
                `(() => {
                const state = window.languageLayout;
                if (!state.trigger.isConnected || state.controls.some(control => !control.isConnected)) throw new Error('Language remounted a settings control');
                if (document.activeElement !== state.trigger) throw new Error('Language moved select focus');
                const last = state.frames.at(-1);
                for (const frame of state.frames) {
                    for (const key of ['x','y','width','height']) {
                        if (Math.abs(frame.rect[key] - state.initial.rect[key]) > 0.5) {
                            throw new Error('Language trigger shifted: ' + JSON.stringify({initial:state.initial, frame, last}));
                        }
                        for (let index = 0; index < state.controls.length; index++) {
                            const initial = state.initial.controls[index][key];
                            const final = last.controls[index][key];
                            const current = frame.controls[index][key];
                            if (current < Math.min(initial, final) - 0.5 || current > Math.max(initial, final) + 0.5) {
                                throw new Error('Settings control had transient reflow: ' + JSON.stringify({index, key, initial, current, final}));
                            }
                        }
                    }
                }
                if (document.documentElement.scrollWidth > innerWidth || document.body.scrollWidth > innerWidth) throw new Error('Settings overflowed horizontally');
                const text = state.trigger.querySelector('span');
                if (text.scrollWidth > text.clientWidth) throw new Error('Built-in language label was truncated');
                return {initial:state.initial, last, frames:state.frames.length};
            })()`
            );
            await browser("screenshot", join(output, `language-layout-${width}-${locale}-${reduced}.png`));
        }
    }
    await browser("set", "media", "dark", "no-preference");
    await openSurface(browser, "?surface=settings");
    await browser("set", "viewport", "920", "680");
    await browser("wait", "input[aria-label='Maximum history entries']");
}

/**
 * Verifies dark, light, and system theme controls along with live theme sync.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyThemeControl(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings");
    await browser("set", "viewport", "920", "680");
    await browser("set", "media", "light", "no-preference");
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("wait", "[role=radiogroup][aria-label='Theme'][data-ready]");
    await browser(
        "eval",
        `document.fonts.ready.then(() => {
        const group = document.querySelector('[role=radiogroup][aria-label="Theme"]');
        const items = [...group.querySelectorAll('[role=radio]')];
        if (items.map(item => item.textContent.trim()).join('|') !== 'System|Light|Dark') {
            throw new Error('Unexpected Theme segments: ' + items.map(item => item.textContent.trim()).join('|'));
        }
        const checked = group.querySelector('[role=radio][aria-checked="true"]');
        if (checked?.textContent.trim() !== 'System') throw new Error('Theme did not start on System');
        const indicator = group.querySelector('.segmented-indicator');
        const ir = indicator.getBoundingClientRect();
        const cr = checked.getBoundingClientRect();
        if (Math.abs(ir.left - cr.left) > 1 || Math.abs(ir.width - cr.width) > 1) {
            throw new Error('Indicator misaligned initially: ' + JSON.stringify({ir, cr}));
        }
        return true;
    })`
    );
    await browser("screenshot", join(output, "theme-segmented-light.png"));
    await browser(
        "eval",
        `(() => {
        const group = document.querySelector('[role=radiogroup][aria-label="Theme"]');
        const row = group.closest('.row');
        const items = [...group.querySelectorAll('[role=radio]')];
        const rect = element => { const {x,y,width,height} = element.getBoundingClientRect(); return {x,y,width,height}; };
        const sample = () => ({
            row: rect(row),
            items: items.map(rect),
            minOpacity: Math.min(...items.map(item => Number.parseFloat(getComputedStyle(item).opacity)))
        });
        const state = window.themeMotion = { group, items, initial: sample(), frames: [], done: false };
        const started = performance.now();
        const frame = () => {
            state.frames.push(sample());
            if (performance.now() - started < 450) requestAnimationFrame(frame);
            else state.done = true;
        };
        requestAnimationFrame(frame);
        return true;
    })()`
    );
    await browser("find", "role", "radio", "click", "--name", "Dark", "--exact");
    await new Promise(resolve =>
    {
        setTimeout(resolve, 60);
    });
    await browser("find", "role", "radio", "click", "--name", "Light", "--exact");
    await browser(
        "wait",
        "--fn",
        "window.themeMotion.done && document.querySelector('[role=radiogroup][aria-label=Theme] [role=radio][aria-checked=true]')?.textContent.trim() === 'Light'"
    );
    await browser(
        "eval",
        `(() => {
        const state = window.themeMotion;
        for (const frame of state.frames) {
            if (frame.minOpacity < 1) throw new Error('Theme segment faded during switch: ' + frame.minOpacity);
            for (const key of ['x','y','width','height']) {
                if (Math.abs(frame.row[key] - state.initial.row[key]) > 0.5) {
                    throw new Error('Theme row shifted: ' + JSON.stringify({initial: state.initial.row, frame: frame.row}));
                }
                for (let index = 0; index < state.items.length; index++) {
                    if (Math.abs(frame.items[index][key] - state.initial.items[index][key]) > 0.5) {
                        throw new Error('Theme segment shifted: ' + JSON.stringify({index, key, initial: state.initial.items[index], frame: frame.items[index]}));
                    }
                }
            }
        }
        const indicator = state.group.querySelector('.segmented-indicator');
        if (indicator.getAnimations().length !== 0) throw new Error('Indicator animation did not settle');
        const light = state.group.querySelector('[role=radio][aria-checked="true"]');
        const ir = indicator.getBoundingClientRect();
        const lr = light.getBoundingClientRect();
        if (Math.abs(ir.left - lr.left) > 1 || Math.abs(ir.width - lr.width) > 1) {
            throw new Error('Indicator did not settle on Light: ' + JSON.stringify({ir, lr}));
        }
        return true;
    })()`
    );
    await browser("press", "ArrowRight");
    await browser(
        "wait",
        "--fn",
        "document.activeElement?.textContent.trim() === 'Dark' && document.activeElement?.getAttribute('aria-checked') === 'true'"
    );
    await browser("press", "ArrowLeft");
    await browser(
        "wait",
        "--fn",
        "document.activeElement?.textContent.trim() === 'Light' && document.activeElement?.getAttribute('aria-checked') === 'true'"
    );
    await browser("press", "ArrowRight");
    await browser(
        "wait",
        "--fn",
        "document.activeElement?.textContent.trim() === 'Dark' && document.activeElement?.getAttribute('aria-checked') === 'true'"
    );
    await browser("press", "ArrowRight");
    await browser(
        "wait",
        "--fn",
        "document.activeElement?.textContent.trim() === 'System' && document.activeElement?.getAttribute('aria-checked') === 'true'"
    );
    await browser("set", "media", "light", "reduced-motion");
    await browser("find", "role", "radio", "click", "--name", "Dark", "--exact");
    await browser(
        "eval",
        `(() => {
        const group = document.querySelector('[role=radiogroup][aria-label="Theme"]');
        const indicator = group.querySelector('.segmented-indicator');
        if (indicator.getAnimations().length !== 0) throw new Error('Reduced motion started an indicator animation');
        const dark = group.querySelector('[role=radio][aria-checked="true"]');
        if (dark?.textContent.trim() !== 'Dark') throw new Error('Reduced motion click did not select Dark');
        const ir = indicator.getBoundingClientRect();
        const dr = dark.getBoundingClientRect();
        if (Math.abs(ir.left - dr.left) > 1 || Math.abs(ir.width - dr.width) > 1) {
            throw new Error('Reduced motion indicator did not snap to Dark: ' + JSON.stringify({ir, dr}));
        }
        return true;
    })()`
    );
    await browser("set", "media", "dark", "no-preference");
    await browser("screenshot", join(output, "theme-segmented-dark.png"));
    await browser("set", "viewport", "620", "520");
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "--fn", "document.documentElement.lang === 'zh-Hans'");
    await browser(
        "eval",
        `document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(resolve))).then(() => {
        if (document.documentElement.scrollWidth > innerWidth || document.body.scrollWidth > innerWidth) {
            throw new Error('Settings overflowed horizontally in narrow Chinese theme view');
        }
        const group = document.querySelector('[role=radiogroup][aria-label="主题"]');
        if (!group) throw new Error('Chinese Theme segmented group missing');
        for (const label of group.querySelectorAll('.segmented-label')) {
            if (label.scrollWidth > label.clientWidth + 0.5) {
                throw new Error('Chinese theme label truncated: ' + label.textContent);
            }
        }
        const indicator = group.querySelector('.segmented-indicator');
        const checked = group.querySelector('[role=radio][aria-checked="true"]');
        const ir = indicator.getBoundingClientRect();
        const cr = checked.getBoundingClientRect();
        if (Math.abs(ir.left - cr.left) > 1 || Math.abs(ir.width - cr.width) > 1) {
            throw new Error('Indicator misaligned after narrow Chinese resize: ' + JSON.stringify({ir, cr}));
        }
        return true;
    })`
    );
    await browser("screenshot", join(output, "theme-segmented-zh-narrow.png"));
    await browser("set", "media", "dark", "no-preference");
    await openSurface(browser, "?surface=settings");
    await browser("set", "viewport", "920", "680");
    await browser("wait", "input[aria-label='Maximum history entries']");
}

/**
 * Verifies long extension configuration descriptions wrap without clipping.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyLongSettingsText(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=long-labels");
    await browser("set", "viewport", "620", "520");
    await browser("wait", ".extension-heading h1");
    for (const locale of ["en", "zh-Hans"])
    {
        await browser("eval", `window.changeSettingsLanguage('${locale}')`);
        await browser("wait", "--fn", `document.documentElement.lang === '${locale}'`);
        await browser(
            "eval",
            `(() => {
            const page = document.querySelector('.extension-page');
            const bad = [...page.querySelectorAll('h1,h2,h3,p,.property-copy,.property-control,.property-control button,.directory-toolbar')]
                .filter(element => element.clientWidth && element.scrollWidth > element.clientWidth + 1)
                .map(element => ({tag:element.tagName, class:element.className, width:element.clientWidth, scroll:element.scrollWidth}));
            if (bad.length) throw new Error('Long translated settings text overflowed: ' + JSON.stringify(bad));
            const columns = [...page.querySelectorAll('.property.scalar')].map(row => {
                const copy = row.querySelector('.property-copy');
                const control = row.querySelector('.property-control');
                return copy && control ? {copy:copy.getBoundingClientRect().width, control:control.getBoundingClientRect().width, row:row.clientWidth} : null;
            }).filter(Boolean);
            if (columns.some(column => column.copy < column.row / 4 || column.control > column.row / 2 + 1)) throw new Error('Long action label displaced settings copy: ' + JSON.stringify(columns));
            return {locale:document.documentElement.lang, columns};
        })()`
        );
        await browser("screenshot", join(output, `settings-long-labels-${locale}.png`));
        await browser("eval", "document.querySelector('.action-group button').scrollIntoView({block:'center'}); true");
        await browser("screenshot", join(output, `settings-long-action-${locale}.png`));
        await browser("eval", "document.querySelector('.extension-heading').scrollIntoView({block:'start'}); true");
    }
    await browser("set", "media", "dark", "no-preference");
    await openSurface(browser, "?surface=settings");
    await browser("set", "viewport", "920", "680");
    await browser("wait", "input[aria-label='Maximum history entries']");
}

/**
 * Verifies searching the About section filters and clears cleanly.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyAboutSearch(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("fill", ".sidebar input", "关于");
    await browser("wait", ".result-group[aria-label='关于']");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('.sidebar input');
        input.setSelectionRange(1, 2);
        window.retainedAboutSearch = { input, group: document.querySelector('.result-group'),
            button: document.querySelector('.result-group h2 button'),
            searches: document.documentElement.dataset.hostSearch,
            resources: document.documentElement.dataset.localizationReads };
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser("wait", ".result-group[aria-label='About']");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedAboutSearch;
        if (document.querySelector('.sidebar input') !== kept.input || kept.input.value !== '关于') throw new Error('About translation replaced the search input or query');
        if (document.activeElement !== kept.input || kept.input.selectionStart !== 1 || kept.input.selectionEnd !== 2) throw new Error('About translation lost search focus or selection');
        if (document.querySelector('.result-group') !== kept.group || document.querySelector('.result-group h2 button') !== kept.button) throw new Error('About translation remounted the search result');
        if (kept.button.textContent.trim() !== 'About') throw new Error('About result retained untranslated text');
        if (document.documentElement.dataset.hostSearch !== kept.searches || document.documentElement.dataset.localizationReads !== kept.resources) throw new Error('About translation repeated search or resource reads');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "About", "--exact");
    await browser("wait", "--fn", "document.querySelector('.about-page h1')?.textContent === 'About'");
    await browser("screenshot", join(output, "settings-about-search-english.png"));
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "--fn", "document.querySelector('.about-page h1')?.textContent === '关于'");
    await browser("wait", ".result-group[aria-label='关于']");
    await browser("screenshot", join(output, "settings-about-search-chinese.png"));
    await browser("fill", ".sidebar input", "");
}

/**
 * Verifies sidebar and content scroll gutters across desktop settings.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyScrollLayout(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=scroll-layout");
    await browser("set", "viewport", "620", "520");
    await browser("wait", "input[aria-label='Maximum history entries']");
    await browser("fill", ".sidebar input", "Clipboard");
    await browser("wait", ".sidebar .result-field");
    await browser("find", "role", "button", "click", "--name", "Syntax highlighting", "--exact");
    await browser("hover", ".sidebar .result-field.active");
    await verifyScrollGutters(browser);
    await browser(
        "eval",
        `(() => {
        const sidebar = document.querySelector('.sidebar .scroll-viewport');
        if (sidebar.scrollHeight <= sidebar.clientHeight) throw new Error('Sidebar scrollbar fixture does not overflow');
        const highlight = document.querySelector('.sidebar .selection-highlight');
        const rail = sidebar.closest('.scroll-area').querySelector('.scroll-track');
        if (highlight.getBoundingClientRect().right > rail.getBoundingClientRect().left - 2) throw new Error('Sidebar highlight overlaps scrollbar');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-sidebar-scrollbar.png"));
    await browser("scrollintoview", ".directory-items");
    await browser("hover", ".directory-items .directory:first-child");
    await verifyScrollGutters(browser);
    await browser("screenshot", join(output, "settings-directory-scrollbar.png"));
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "--fn", "document.documentElement.lang === 'zh-Hans'");
    await browser("set", "viewport", "920", "680");
    await verifyScrollGutters(browser);
    await openSurface(browser, "?surface=settings");
    await browser("wait", "input[aria-label='Maximum history entries']");
}
