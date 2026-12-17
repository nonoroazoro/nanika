import { join } from "node:path";

import { FileRevealFixture } from "../FileRevealFixture.ts";
import { NativeFixture } from "../NativeFixture.ts";

import type { E2eDriver, E2eSession } from "../E2eSession.ts";

/**
 * Verify full desktop integration across launcher navigation, confirmation, localization,
 * application reveal/names, Clipboard preview, and native folder picker cancellation.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runApplicationScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    const search = await driver.$("input[aria-label='Search for apps and commands']");
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    session.assertions.push("OS global shortcut restores the launcher");
    await search.setValue("System");
    await (await driver.$("[role=option][aria-posinset='2']")).waitForExist({ timeout: 15000 });
    const selected = () => driver.$("[role=option][aria-selected=true]");
    const firstSelection = await (await selected()).getAttribute("id");
    await session.key("down", async () =>
    {
        await session.wait(
            async () => (await (await selected()).getAttribute("id")) !== firstSelection,
            "next search result"
        );
    });
    await session.key("up", async () =>
    {
        await session.wait(
            async () => (await (await selected()).getAttribute("id")) === firstSelection,
            "previous search result"
        );
    });
    session.assertions.push("native arrow keys navigate actual search results");
    await search.setValue("Empty Trash");
    const trash = await driver.$("[role=option] .title[title='Empty Trash']");
    await trash.waitForExist({ timeout: 15000 });
    await trash.click();
    await (await driver.$("[role=alertdialog]")).waitForExist({ timeout: 5000 });
    await session.key("escape", async () =>
    {
        await (await driver.$("[role=alertdialog]")).waitForExist({ reverse: true, timeout: 5000 });
    });
    await session.window("launcher", true, true);
    session.assertions.push("system confirmation cancels through native Escape without hiding launcher");
    await trash.click();
    await (await driver.$("[role=alertdialog]")).waitForExist({ timeout: 5000 });
    await session.key("switch-app", async () => session.window("launcher", false));
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await session.wait(
        async () =>
            await driver.execute(
                "return document.activeElement === document.querySelector('.launcher input[role=combobox]')"
            ) === true,
        "native restoration of search input focus"
    );
    await (await driver.$("[role=alertdialog]")).waitForExist({ reverse: true, timeout: 5000 });
    if (await search.getValue() !== "Empty Trash")
    {
        throw new Error("Focus loss discarded the launcher's query");
    }
    session.assertions.push(
        "OS app switching dismisses confirmation; shortcut restores the previous query without a stale dialog"
    );
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await (await driver.$("input[aria-label='Search settings']")).waitForExist({ timeout: 10000 });
    await driver.saveScreenshot(join(session.output, "settings.png"));
    session.assertions.push("native settings shortcut opens the actual Settings window");
    await driver.switchToWindow("launcher");
    await driver.execute(`
        window.__nanikaLocalizationBaseline = {
            input: document.querySelector('input[aria-label="Search for apps and commands"]'),
            query: document.querySelector('input[aria-label="Search for apps and commands"]').value,
            selected: document.querySelector('[role=option][aria-selected=true]')
        };
    `);
    await driver.switchToWindow("settings");
    await _selectLanguage(session, driver, "zh-Hans", "zh-Hans");
    await driver.execute(`
        const names = [...document.querySelectorAll('.sidebar button')].map(button => button.textContent.trim());
        for (const name of ['应用程序', '脚本', '计算器', '剪贴板历史', '系统']) {
            if (!names.includes(name)) throw new Error('Missing packaged extension translation: ' + name);
        }
    `);
    session.assertions.push(
        "all built-in names render Chinese from packaged resources through authorized metadata reads"
    );
    await driver.saveScreenshot(join(session.output, "settings-chinese.png"));
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await session.wait(
        async () => await driver.execute("return document.documentElement.lang === 'zh-Hans'") === true,
        "launcher localization delivery"
    );
    await driver.execute(`
        const before = window.__nanikaLocalizationBaseline;
        if (document.querySelector('input[aria-label="搜索应用和命令"]') !== before.input
            || before.input.value !== before.query
            || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
            throw new Error('Language switching replaced launcher state');
        }
        if (before.selected.querySelector('.collection-title').textContent !== '清倒废纸篓'
            || before.selected.querySelector('.subtitle').textContent !== '系统'
            || before.selected.querySelector('mark')) {
            throw new Error('Packaged root candidate did not translate coherently');
        }
    `);
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage(session, driver, "en", "en");
    session.assertions.push(
        "real language saves update both retained WebViews, native title and tray labels without replacing launcher query or selection"
    );
    const systemLanguage = await Bun.file(join(session.stateDir, "system-language.json")).json() as { locale: string; };
    if (systemLanguage.locale !== "en" && systemLanguage.locale !== "zh-Hans")
    {
        throw new Error("Native system-language observation returned an unsupported locale");
    }
    await _selectLanguage(session, driver, "system", systemLanguage.locale);
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await session.wait(
        async () => await driver.execute("return document.documentElement.lang") === systemLanguage.locale,
        "Follow System delivery to Launcher"
    );
    await driver.execute(`
        const before = window.__nanikaLocalizationBaseline;
        if (document.querySelector('.launcher input[role=combobox]') !== before.input
            || before.input.value !== before.query
            || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
            throw new Error('Follow System replaced retained launcher state');
        }
    `);
    await Bun.write(
        join(session.output, "system-language.json"),
        Bun.file(join(session.stateDir, "system-language.json"))
    );
    session.assertions.push(
        "Follow System saves the preference and converges both retained WebViews and native title on the current OS language"
    );
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage(session, driver, "en", "en");
    await runShortcutsScenario(session, driver);
    if (process.platform === "darwin")
    {
        await _verifyApplicationNames(session, driver);
    }
    const marker = session.identity;
    const copiedHtml = (await Bun.file(
        join(session.root, "apps/desktop/frontend/tests/syntax/fixtures/inline-chart.txt")
    ).text()).replace("<title>", `<title>${marker} `);
    const clipboard = new NativeFixture([session.executable, "clipboard", copiedHtml], "clipboard");
    session.setClipboard(clipboard);
    await clipboard.expect("seeded", session.signal);
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await search.setValue("Clipboard History");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Clipboard History']"))
        .waitForExist({ timeout: 15000 });
    await session.key("enter", async () =>
    {
        await (await driver.$("button[aria-label='\u2068Clipboard History\u2069 menu']")).waitForExist({
            timeout: 10000
        });
    });
    session.assertions.push("native Enter opens the selected extension through the real runtime");
    const filter = await driver.$("input[aria-label='Search clipboard history']");
    await filter.setValue(marker);
    await driver.waitUntil(async () =>
    {
        const items = await driver.$$("[role=option]");
        const item = items[0];
        return items.length === 1 && item !== undefined && (await item.getText()).includes(marker);
    }, { timeout: 15000 });
    await driver.waitUntil(async () =>
    {
        return (await driver.$$(".text-document [class^='syntax-token-']")).length > 0;
    }, { timeout: 5000 });
    const preview = await driver.$(".text-document");
    if (await preview.getProperty("textContent") !== copiedHtml)
    {
        throw new Error("First Clipboard HTML preview changed the copied source");
    }
    session.assertions.push("first Clipboard HTML preview highlights from a cold worker without copying again");
    const openedAt = await driver.execute<number, []>("return performance.timeOrigin");
    // The first preview previously triggered a delayed document reload in dev.
    // Keep the real runtime open beyond that delay to cover packaged behavior too.
    await Bun.sleep(3000);
    session.signal.throwIfAborted();
    if (
        await driver.execute<number, []>("return performance.timeOrigin") !== openedAt
        || !await filter.isExisting() || await filter.getValue() !== marker
    )
    {
        throw new Error("First Clipboard preview reloaded or returned to the launcher");
    }
    session.assertions.push("first Clipboard preview remains in the same document and extension after three seconds");
    await (await driver.$("button[aria-label='\u2068Clipboard History\u2069 menu']")).click();
    await (await driver.$("[role=menu]")).waitForExist({ timeout: 5000 });
    await driver.execute(`
        const areas = [...document.querySelectorAll('.scroll-area')].filter(area => area.clientWidth && area.clientHeight);
        if (areas.length < 2) throw new Error('Native list and detail scroll areas were not present');
        for (const area of areas) {
            const viewport = area.querySelector(':scope > .scroll-viewport');
            const rail = area.querySelector(':scope > .scroll-track');
            if (viewport.getBoundingClientRect().right > rail.getBoundingClientRect().left - 2)
                throw new Error('Native scrollbar overlaps content: ' + area.className);
        }
        const menuBody = document.querySelector('[role=menu] .context-menu-body, [role=menu] .scroll-area');
        if (!menuBody || !menuBody.clientWidth || !menuBody.clientHeight || menuBody.scrollWidth > menuBody.clientWidth + 1) {
            throw new Error('Native context menu body did not lay out without horizontal overflow');
        }
    `);
    session.assertions.push("native list, detail and menu scrollbars have separate content boundaries");
    const menuItems = await driver.$$("[role=menuitem]");
    const settingsItem = await menuItems.find(async item => (await item.getText()).startsWith("Settings"));
    if (!settingsItem)
    {
        throw new Error("Extension menu has no Settings item");
    }
    await settingsItem.click();
    await session.window("settings", true, true);
    await driver.switchToWindow("settings");
    await (await driver.$("input[aria-label='Maximum history entries']")).waitForExist({ timeout: 10000 });
    await driver.saveScreenshot(join(session.output, "extension-settings.png"));
    session.assertions.push("extension menu Settings navigates the actual Settings window to Clipboard");
    const sections = await driver.$$("nav[aria-label='Settings sections'] button");
    const applications = await sections.find(async item => (await item.getText()).trim() === "Applications");
    if (!applications)
    {
        throw new Error("Settings has no Applications section");
    }
    await applications.click();
    await (await driver.$(".directories[role=group][aria-labelledby]")).waitForExist({ timeout: 10000 });
    const groups = await driver.$$(".directories[role=group][aria-labelledby]");
    const directories = await groups.find(async group => (await (await group.$("h3")).getText()).trim() === "Folders");
    if (!directories)
    {
        throw new Error("Applications settings has no Folders group");
    }
    const previousPaths = await directories.getText();
    const configFile = Bun.file(join(session.stateDir, "config/extensions/com.nanika.application.jsonc"));
    const previousConfig = await configFile.exists() ? await configFile.text() : null;
    await (await directories.$(".directory-toolbar > button")).click();
    await session.wait(async () => session.pickerOpen(), "native folder picker");
    await session.key("escape", async () =>
    {
        await session.wait(async () => !await session.pickerOpen(), "folder picker cancellation");
    });
    await session.window("settings", true, true);
    const currentConfig = await configFile.exists() ? await configFile.text() : null;
    if (await directories.getText() !== previousPaths || currentConfig !== previousConfig)
    {
        throw new Error("Cancelling the folder picker changed configured folders");
    }
    session.assertions.push("native folder picker opens and cancels without changing configuration");
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await filter.setValue(marker);
    await driver.waitUntil(async () =>
    {
        const items = await driver.$$("[role=option]");
        const item = items[0];
        return items.length === 1 && item !== undefined && (await item.getText()).includes(marker);
    }, { timeout: 15000 });
    await clipboard.command("replace", "replaced", session.signal);
    await session.key("enter", async () => session.window("launcher", false));
    await clipboard.command("verify", "verified", session.signal);
    session.assertions.push("real clipboard capture and selected-entry copy round trip preserve the fixture text");
}

/**
 * Verify native OS IME composition, language switching mid-composition, and Escape cancellation.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runImeScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await (await driver.$('[role=combobox][aria-label="Language"]')).waitForExist({ timeout: 10000 });
    await session.activate();
    const imeSearch = await driver.$(".launcher input[role=combobox]");
    await imeSearch.setValue("Clipboard History");
    await (await driver.$("[role=option] .title[title='Clipboard History']")).waitForExist({ timeout: 15000 });
    await imeSearch.click();
    await driver.execute(`
        window.__nanikaE2eComposition = { active: false, starts: 0, updates: 0, ends: 0, committed: '' };
        for (const type of ['compositionstart', 'compositionupdate', 'compositionend']) {
            window.addEventListener(type, event => {
                const state = window.__nanikaE2eComposition;
                // WebView2 can report an untrusted compositionend after a native
                // IME commit. Only accept it following a trusted native start.
                if (!event.isTrusted && (type !== 'compositionend' || !state.active)) return;
                if (type === 'compositionstart') { state.active = true; state.starts++; }
                else if (type === 'compositionupdate') state.updates++;
                else { state.active = false; state.ends++; state.committed = event.data; }
            }, true);
        }
    `);
    const ime = new NativeFixture([session.executable, "ime", String(session.pid)], "input source");
    session.setIme(ime);
    await ime.expect("selected", session.signal);
    if (session.imeShortcut)
    {
        const shortcut = session.imeShortcut;
        await session.launcherReady();
        await imeSearch.click();
        await session.key(shortcut, async () =>
        {
            session.setImeShortcutActive(true);
            await session.launcherReady();
        });
    }
    await session.key("n", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.active === true"),
            "trusted native IME composition start"
        );
    });
    await session.key("i", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.updates >= 2"),
            "native IME composition update"
        );
    });
    await _switchImeLanguage(session, driver, "zh-Hans");
    await session.key("enter", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 1"),
            "native IME composition commit"
        );
    });
    await session.window("launcher", true, true);
    const committed = await driver.execute<string, []>("return window.__nanikaE2eComposition.committed");
    if (
        typeof committed !== "string" || !committed || !await imeSearch.isExisting()
        || !(await imeSearch.getValue()).includes(committed)
    )
    {
        throw new Error("IME Enter submitted a launcher action or discarded the composed text");
    }
    session.assertions.push("trusted native IME composition commits with Enter without invoking a launcher action");
    await imeSearch.setValue("Clipboard History");
    await session.key("n", async () =>
    {
        await session.wait(
            async () =>
                await driver.execute<boolean, []>(
                    "return window.__nanikaE2eComposition.active && window.__nanikaE2eComposition.starts === 2"
                ),
            "second native IME composition"
        );
    });
    await _switchImeLanguage(session, driver, "en");
    await session.key("escape", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 2"),
            "native IME composition cancellation"
        );
    });
    await session.window("launcher", true, true);
    if (!await imeSearch.isExisting())
    {
        throw new Error("IME Escape left the launcher search");
    }
    session.assertions.push("native IME Escape cancels composition without hiding the launcher");
    await session.key("escape", async () => session.window("launcher", false));
    session.assertions.push("ordinary Escape after composition still hides the launcher");
    await Bun.write(
        join(session.output, "composition.json"),
        JSON.stringify(
            await driver.execute("return window.__nanikaE2eInput"),
            null,
            2
        )
    );
}

/**
 * Verify native file reveal shortcut and context-menu reveal flow on fixture applications.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runShortcutsScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    const macos = process.platform === "darwin";
    const query = macos ? "Nanika NetEaseMusic" : "Nanika Reveal";
    const file = macos ? "Nanika Music.app" : "Nanika Reveal.exe";
    const fixture = await FileRevealFixture.open(join(session.stateDir, "applications", file));
    session.setFileReveal(fixture);
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    const search = await driver.$(".launcher input[role=combobox]");
    await search.setValue(query);
    await (await driver.$(`[role=option][aria-selected=true] .title[title='${query}']`))
        .waitForExist({ timeout: 15000 });
    await driver.execute(`
        document.querySelector('[role=option][aria-selected=true]').dispatchEvent(
            new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 80, clientY: 110 })
        );
    `);
    const menu = await driver.$("[role=menu]");
    await menu.waitForDisplayed({ timeout: 5000 });
    await driver.waitUntil(async () =>
        await driver.execute(`
        return getComputedStyle(document.querySelector('[role=menu]')).opacity === '1';
    `) === true, { timeout: 5000 });
    const hints = await menu.$(".shortcut-keys");
    const keys = await hints.$$("kbd");
    // Enter is rendered as an SVG keycap, so getText() cannot observe its glyph.
    if (
        keys.length !== 2 || (await hints.$(".key-label").getText()) !== (macos ? "⌘" : "Ctrl")
        || !await hints.$("kbd:last-child svg").isExisting()
    )
    {
        throw new Error(
            "Application menu did not render its declared reveal shortcut"
        );
    }
    await session.key("escape", async () =>
    {
        await menu.waitForExist({ reverse: true, timeout: 5000 });
    });
    try
    {
        await session.key("primary-enter", async () => session.window("launcher", false));
        await session.wait(async () => fixture.selected(), "file manager selection of the fixture application");
        await driver.execute(`
            if (!window.__nanikaE2eInput.some(event => event.type === 'keydown'
                    && event.key === 'Enter' && event.${macos ? "meta" : "control"} && event.trusted)) {
                throw new Error('Reveal did not receive a trusted primary+Enter event');
            }
        `);
    }
    finally
    {
        await fixture.close();
        session.setFileReveal(undefined);
    }
    session.assertions.push("native primary+Enter reveals the fixture application; owned file manager windows closed");
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    if (await search.getValue() !== query)
    {
        throw new Error("Reveal shortcut discarded the search query");
    }
    session.assertions.push("OS shortcut restores the retained query after application reveal");
    const secondReveal = await FileRevealFixture.open(join(session.stateDir, "applications", file));
    session.setFileReveal(secondReveal);
    try
    {
        await driver.execute(`
            document.querySelector('[role=option][aria-selected=true]').dispatchEvent(
                new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 80, clientY: 110 })
            );
        `);
        const revealItem = await driver.$(
            `[role=menuitem] .action-label[title="${macos ? "Show in Finder" : "Open file location"}"]`
        );
        await revealItem.waitForDisplayed({ timeout: 5000 });
        await revealItem.click();
        await session.window("launcher", false);
        await session.wait(async () => secondReveal.selected(), "context-menu file reveal");
        await session.key("launcher", async () => session.window("launcher", true, true));
        await session.launcherReady();
        // Let queued WebView publications drain before asserting restoration is stable.
        await driver.execute("return new Promise(resolve => setTimeout(resolve, 1000));");
        await session.window("launcher", true, true);
        if (await search.getValue() !== query)
        {
            throw new Error("Context-menu reveal discarded the retained query");
        }
    }
    finally
    {
        await secondReveal.close();
        session.setFileReveal(undefined);
    }
    session.assertions.push("context-menu reveal restores on the first OS shortcut and stays visible");
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
}

async function _verifyApplicationNames(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    const search = await driver.$(".launcher input[role=combobox]");
    await driver.execute(`
        window.__nanikaApplicationNameBaseline = {
            input: document.querySelector('.launcher input[role=combobox]'),
            selected: document.querySelector('[role=option][aria-selected=true]')
        };
    `);
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage(session, driver, "zh-Hans", "zh-Hans");
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await (await driver.$("[role=option] .title[title='Nanika 网易云音乐']"))
        .waitForExist({ timeout: 15000 });
    await driver.execute(`
        const before = window.__nanikaApplicationNameBaseline;
        if (document.querySelector('.launcher input[role=combobox]') !== before.input
            || before.input.value !== 'Nanika NetEaseMusic'
            || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
            throw new Error('Native application translation replaced query, input or selection');
        }
    `);
    for (const query of ["网易", "音乐", "wy", "yy", "netease", "music", "ミュージック"])
    {
        await search.setValue(query);
        await (await driver.$("[role=option] .title[title='Nanika 网易云音乐']"))
            .waitForExist({ timeout: 15000 });
    }
    for (
        const [query, title] of [
            ["網易", "Nanika 網易雲音樂"],
            ["traditional", "Nanika 網易雲音樂"],
            ["undetermined", "Nanika 網易雲音樂"],
            ["american", "Nanika 網易雲音樂"],
            ["音楽箱", "Nanika 音楽箱"]
        ] as const
    )
    {
        await search.setValue(query);
        await (await driver.$(`.collection-title=${title}`))
            .waitForExist({ timeout: 15000 });
    }
    await search.setValue("Nanika");
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage(session, driver, "en", "en");
    await session.key("launcher", async () => session.window("launcher", true, true));
    await session.launcherReady();
    await (await driver.$("[role=option] .title[title='Nanika Traditional Music']"))
        .waitForExist({ timeout: 15000 });
    await (await driver.$("[role=option] .title[title='Nanika 音楽箱']"))
        .waitForExist({ timeout: 15000 });
    await (await driver.$("[role=option] .title[title='Nanika NetEaseMusic']"))
        .waitForExist({ timeout: 15000 });
    session.assertions.push(
        "English cold-start native App names switch to Chinese without replacing input or selection; all source names remain searchable; Traditional Chinese and Japanese-only entries remain visible; empty defaults survive discovery and unknown languages never outrank English"
    );
    await session.key("settings", async () => session.window("settings", true, true));
    await driver.switchToWindow("settings");
}

async function _switchImeLanguage(
    session: E2eSession,
    driver: E2eDriver,
    locale: "en" | "zh-Hans"
): Promise<void>
{
    await driver.execute(`
        const input = document.querySelector('.launcher input[role=combobox]');
        const composition = window.__nanikaE2eComposition;
        if (!composition.active || document.activeElement !== input || !document.hasFocus()) {
            throw new Error('Expected focused native composition before language save');
        }
        window.__nanikaE2eImeBaseline = {
            input, value: input.value, start: input.selectionStart, end: input.selectionEnd,
            direction: input.selectionDirection, starts: composition.starts, ends: composition.ends,
            updates: composition.updates
        };
    `);
    // The maintained driver's window switch selects a WebView without changing OS focus.
    // Invoke from Settings because the real command authorizes that window as its caller.
    await driver.switchToWindow("settings");
    await driver.execute(
        `
        const locale = arguments[0];
        window.__nanikaE2eLanguageSave = null;
        const done = result => { window.__nanikaE2eLanguageSave = result; };
        window.__TAURI_INTERNALS__.invoke('save_host_settings', {
            request: { key: 'language', value: locale }
        }).then(result => {
            done(!result.error && result.saved.language === locale && result.effective?.language === locale
                ? 'saved' : JSON.stringify(result));
        }, error => done(JSON.stringify(error)));
    `,
        locale
    );
    await session.wait(
        async () => await driver.execute("return window.__nanikaE2eLanguageSave !== null"),
        "language save completion during native composition"
    );
    const result = await driver.execute<string, []>("return window.__nanikaE2eLanguageSave");
    if (result !== "saved")
    {
        throw new Error(`Language save during native composition failed: ${result}`);
    }
    await driver.switchToWindow("launcher");
    await session.wait(
        async () => await driver.execute("return document.documentElement.lang") === locale,
        "language delivery during native composition"
    );
    await session.window("launcher", true, true);
    await driver.execute(`
        const before = window.__nanikaE2eImeBaseline;
        const input = document.querySelector('.launcher input[role=combobox]');
        const composition = window.__nanikaE2eComposition;
        if (input !== before.input || document.activeElement !== input || !document.hasFocus()
            || input.value !== before.value || input.selectionStart !== before.start
            || input.selectionEnd !== before.end || input.selectionDirection !== before.direction
            || !composition.active || composition.starts !== before.starts
            || composition.ends !== before.ends || composition.updates !== before.updates) {
            throw new Error('Language save interrupted native composition or replaced its input state');
        }
    `);
    session.assertions.push(
        `real language save to ${locale} preserves native composition, input identity, focus and selection`
    );
}

async function _selectLanguage(
    session: E2eSession,
    driver: E2eDriver,
    preference: "en" | "system" | "zh-Hans",
    locale: string
): Promise<void>
{
    // Driver click focuses the control; native keys exercise the actual Select contract.
    await (await driver.$('[role=combobox][aria-label="Language"], [role=combobox][aria-label="语言"]')).click();
    const highlighted = () => driver.$("[role=option][data-highlighted]");
    await session.key("enter", async () =>
    {
        await (await highlighted()).waitForExist({ timeout: 5000 });
    });
    const options = ["system", "en", "zh-Hans"];
    let current = options.indexOf(await (await highlighted()).getAttribute("data-value") ?? "");
    const target = options.indexOf(preference);
    if (current < 0)
    {
        throw new Error("Language selector has no recognized highlighted option");
    }
    while (current !== target)
    {
        const direction = current < target ? "down" : "up";
        current += current < target ? 1 : -1;
        const expected = options[current];
        await session.key(direction, async () =>
        {
            await session.wait(
                async () => await (await highlighted()).getAttribute("data-value") === expected,
                "language option"
            );
        });
    }
    await driver.execute(`
        const trigger = document.querySelector('[role=combobox][aria-label="Language"], [role=combobox][aria-label="语言"]');
        const measure = () => { const {x,y,width,height} = trigger.getBoundingClientRect(); return {x,y,width,height}; };
        const layout = window.__nanikaLanguageLayout = { trigger, initial: measure(), frames: [], done: false };
        const started = performance.now();
        const sample = () => {
            layout.frames.push(measure());
            if (performance.now() - started < 700) requestAnimationFrame(sample);
            else layout.done = true;
        };
        requestAnimationFrame(sample);
    `);
    await session.key("enter", async () =>
    {
        await session.wait(
            async () =>
                (await Bun.file(join(session.stateDir, "config/nanika.jsonc")).text())
                    .match(/"language"\s*:\s*"([^"]+)"/u)?.[1] === preference,
            "persisted language preference"
        );
    });
    await session.wait(
        async () => await driver.execute("return document.documentElement.lang") === locale,
        "Settings language delivery"
    );
    await session.wait(
        async () => await driver.execute("return window.__nanikaLanguageLayout.done"),
        "language layout sampling"
    );
    await driver.execute(`
        const layout = window.__nanikaLanguageLayout;
        if (!layout.trigger.isConnected || document.activeElement !== layout.trigger) throw new Error('Language replaced the native select or its focus');
        for (const frame of layout.frames) {
            for (const key of ['x','y','width','height']) {
                if (Math.abs(frame[key] - layout.initial[key]) > 0.5) throw new Error('Native language trigger shifted: ' + JSON.stringify({initial:layout.initial, frame}));
            }
        }
        delete window.__nanikaLanguageLayout;
    `);
    await session.wait(
        async () =>
        {
            const native = await session.state();
            return native.windows.settings?.title === (locale === "en" ? "Nanika Settings" : "Nanika 设置")
                && native.trayLabels[0] === (locale === "en" ? "Open Nanika" : "打开 Nanika")
                && native.trayLabels[1] === (locale === "en" ? "Quit" : "退出");
        },
        "localized native Settings title and tray labels"
    );
}
