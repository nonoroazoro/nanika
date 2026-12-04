import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify the shared app-list geometry against adjacent selected and hovered rows.
 * @param browser Owned browser session
 * @param selector List scope
 */
export async function verifyListLayout(browser: BrowserCommand, selector: string): Promise<void>
{
    await browser("hover", `${selector} [role=option][aria-posinset='2']`);
    await browser(
        "eval",
        `(() => {
        const items = [...document.querySelectorAll('${selector} [role=option]')].slice(0, 2);
        if (items.length !== 2 || items[0].getAttribute('aria-selected') !== 'true' || !items[1].matches(':hover'))
            throw new Error('Spacing fixture needs adjacent selected and hovered rows');
        const rows = items.map(item => item.matches('.collection-row') ? item : item.querySelector('.collection-row'));
        const geometry = rows.map(row => {
            const rect = row.getBoundingClientRect();
            const style = getComputedStyle(row);
            const icon = row.querySelector('.collection-icon').getBoundingClientRect();
            if (style.backgroundClip !== 'padding-box' || style.backgroundColor === 'rgba(0, 0, 0, 0)')
                throw new Error('Selected/hovered background did not respect the row spacing');
            return {top:rect.top, height:rect.height, paintTop:rect.top+parseFloat(style.borderTopWidth),
                paintBottom:rect.bottom-parseFloat(style.borderBottomWidth), iconX:icon.left-rect.left,
                iconCenter:icon.top+icon.height/2-rect.top};
        });
        const [first, second] = geometry;
        if (geometry.some(row => row.height !== 52 || row.iconCenter !== 26 || row.iconX !== 12)
            || second.top-first.top !== 52 || second.paintTop-first.paintBottom !== 4)
            throw new Error('Collection row geometry changed: ' + JSON.stringify(geometry));
        return geometry;
    })()`
    );
}
